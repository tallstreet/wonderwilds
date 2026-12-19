#!/usr/bin/env python3
"""Compile the supplied NSW authoring graph into private tasks and bounded public assets.

Unknown media/assessment specifications fail closed to explicit supported workshops.
The original source remains intact for authoring; it is never imported by the browser.
"""
import collections
from fractions import Fraction
import hashlib
import json
import math
import pathlib
import re
import sys
import xml.etree.ElementTree as ET
from xml.sax.saxutils import escape

ROOT = pathlib.Path(__file__).resolve().parents[1]
PACK = ROOT / 'content/curriculum/nsw'
ASSETS = ROOT / 'frontend/public/assets/learning/nsw'
PUBLIC = ROOT / 'frontend/public'
AUDIO_MANIFEST = ROOT / 'content/activities/audio-v1.json'
AUDIO_ID_RE = re.compile(r'^ww-audio-[a-z0-9-]+$')
AUDIO_PATH_RE = re.compile(r'^/assets/learning/audio/[a-z0-9-]+\.(wav|mp3|ogg)$')
CHECK = '--check' in sys.argv

class Unsupported(ValueError):
    pass


def audio_asset_id(audio_spec):
    """Deterministic allowlist ID for an authored audio specification."""
    if not isinstance(audio_spec, dict):
        return None
    script = audio_spec.get('script')
    if not isinstance(script, str) or not script.strip():
        return None
    locale = str(audio_spec.get('locale') or 'en-AU').strip()
    note = str(audio_spec.get('production_note') or '').strip()
    delivery = str(audio_spec.get('producer_delivery') or '').strip()
    payload = f'{locale}\n{script.strip()}\n{note}\n{delivery}'.encode() if delivery else f'{locale}\n{script.strip()}\n{note}'.encode()
    return 'ww-audio-nsw-' + hashlib.sha256(payload).hexdigest()[:16]


def approved_audio_assets():
    """Return asset IDs explicitly reviewed in audio-v1.json with an existing file on disk."""
    if not AUDIO_MANIFEST.is_file():
        return set()
    manifest = json.loads(AUDIO_MANIFEST.read_text())
    approved = set()
    for entry in manifest.get('assets', []):
        asset_id = entry.get('id', '')
        path = entry.get('path', '')
        file_path = PUBLIC / path.lstrip('/') if isinstance(path, str) else None
        expected_sha = entry.get('sha256')
        if (
            entry.get('reviewStatus') == 'reviewed'
            and isinstance(asset_id, str)
            and AUDIO_ID_RE.match(asset_id)
            and isinstance(path, str)
            and AUDIO_PATH_RE.match(path)
            and file_path is not None
            and file_path.is_file()
            and (expected_sha is None or hashlib.sha256(file_path.read_bytes()).hexdigest() == expected_sha)
        ):
            approved.add(asset_id)
    return approved


def write(path, data):
    text = json.dumps(data, ensure_ascii=False, indent=2) + '\n'
    if CHECK:
        assert path.read_text() == text, f'Generated curriculum drift: {path}'
    else:
        path.write_text(text)


def asset(svg):
    if '<!' in svg or '<?' in svg:
        raise Unsupported('Unsupported SVG declaration')
    tree = ET.fromstring(svg)
    tags = {'svg', 'g', 'path', 'rect', 'circle', 'ellipse', 'line', 'polygon', 'polyline', 'text'}
    attrs = {'width', 'height', 'viewBox', 'x', 'y', 'x1', 'y1', 'x2', 'y2', 'cx', 'cy', 'r', 'rx', 'ry', 'points', 'd', 'fill', 'stroke', 'stroke-width', 'stroke-dasharray', 'transform', 'font-family', 'font-size', 'font-weight', 'text-anchor'}
    for node in tree.iter():
        if node.tag.split('}')[-1] not in tags or not set(node.attrib) <= attrs:
            raise Unsupported('Unsafe SVG element or attribute')
        if any(re.search(r'url\s*\(|javascript:|https?:|data:', v, re.I) for v in node.attrib.values()):
            raise Unsupported('External SVG reference')
    digest = hashlib.sha256(svg.encode()).hexdigest()
    ASSETS.mkdir(parents=True, exist_ok=True)
    path = ASSETS / f'{digest}.svg'
    if CHECK:
        assert path.read_text() == svg, f'Generated asset drift: {path}'
    else:
        path.write_text(svg)
    return {'kind': 'diagram', 'assetId': digest, 'description': 'Question diagram. Ask for an accessible supported activity if needed.'}


def icon_svg(name):
    icons = json.loads((PACK/'icons-v1.json').read_text())
    icon = icons.get(name)
    if not icon: raise Unsupported('Unverified icon: '+name)
    return '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 '+str(icon['width'])+' '+str(icon['height'])+'">'+''.join('<path fill="#35684b" d="'+escape(p)+'"/>' for p in icon['paths'])+'</svg>'


def clock_coordinate(value):
    """Keep libm's insignificant last bits out of content-addressed SVG hashes."""
    # A millionth of a view-box unit is far below display precision. Strip both
    # trailing zeroes and negative zero so cardinal hands have stable spelling.
    text = f'{value:.6f}'.rstrip('0').rstrip('.')
    return '0' if text == '-0' else text


def parse_num(value):
    if isinstance(value, (int, float)):
        return float(value)
    return float(Fraction(str(value).strip()))


def _object_set_body(v):
    if v.get('object') in ('shell', 'shells'):
        # A neutral shell silhouette; count and positions come only from the source.
        base = ''.join(f'<g transform="translate({o["x"]} {o["y"]})"><path d="M-5 0 Q-7-6-3-6 Q0-9 3-6 Q7-6 5 0 L1 5 L-1 5 Z" fill="#b98c62" stroke="#614a34" stroke-width="0.5"/><path d="M0 4V-6 M0 4L-4-4 M0 4L4-4" fill="none" stroke="#614a34" stroke-width="0.5"/></g>' for o in v['objects'])
    elif v.get('object') == 'duck':
        base = ''.join(f'<g transform="translate({o["x"]} {o["y"]})"><path d="M-6 1 Q-6 7 1 6 Q7 5 5 0 L5-2 Q8-7 3-7 Q-1-7 0-2 L-2 1Z" fill="#e4b946" stroke="#735822" stroke-width="0.5"/><path d="M5-5L9-3L5-2Z" fill="#b56b31"/><circle cx="4" cy="-5" r="0.5"/></g>' for o in v['objects'])
    elif v.get('object') == 'blocks':
        base = ''.join(f'<rect x="{o["x"]-5}" y="{o["y"]-5}" width="10" height="10" fill="#548dab" stroke="#254b3a"/>' for o in v['objects'])
    elif v.get('object') == 'buttons':
        base = ''.join(f'<g transform="translate({o["x"]} {o["y"]})"><circle r="5" fill="#548dab" stroke="#254b3a"/><circle cx="-1.5" r="0.8" fill="white"/><circle cx="1.5" r="0.8" fill="white"/></g>' for o in v['objects'])
    else:
        base = ''.join(f'<circle cx="{o["x"]}" cy="{o["y"]}" r="5" fill="#35684b"/>' for o in v['objects'])
    crossed = set(v.get('crossed_out_ids') or []) | set(v.get('removed_object_ids') or [])
    if crossed:
        f = clock_coordinate
        marks = ''.join(
            f'<line x1="{f(o["x"]-6)}" y1="{f(o["y"]-6)}" x2="{f(o["x"]+6)}" y2="{f(o["y"]+6)}" stroke="#c76b50" stroke-width="1.8"/>'
            f'<line x1="{f(o["x"]-6)}" y1="{f(o["y"]+6)}" x2="{f(o["x"]+6)}" y2="{f(o["y"]-6)}" stroke="#c76b50" stroke-width="1.8"/>'
            for o in v['objects']
            if o.get('id') in crossed
        )
        return base + marks
    return base


def _iso_cube(cx, cy, s):
    f = clock_coordinate
    dx = s * 0.8660254
    dy = s * 0.5
    top = f'{f(cx)},{f(cy-s)} {f(cx+dx)},{f(cy-dy)} {f(cx)},{f(cy)} {f(cx-dx)},{f(cy-dy)}'
    left = f'{f(cx-dx)},{f(cy-dy)} {f(cx)},{f(cy)} {f(cx)},{f(cy+s)} {f(cx-dx)},{f(cy+dy)}'
    right = f'{f(cx+dx)},{f(cy-dy)} {f(cx+dx)},{f(cy+dy)} {f(cx)},{f(cy+s)} {f(cx)},{f(cy)}'
    return (
        f'<polygon points="{top}" fill="#a8d2c0" stroke="#254b3a" stroke-width="0.8"/>'
        f'<polygon points="{left}" fill="#548dab" stroke="#254b3a" stroke-width="0.8"/>'
        f'<polygon points="{right}" fill="#35684b" stroke="#254b3a" stroke-width="0.8"/>'
    )


def _render_cube_cluster(positions, ox, oy, scale):
    dx = scale * 0.8660254
    dy = scale * 0.5
    ordered = sorted(positions, key=lambda p: (p[0] + p[1], p[2], p[0], p[1]))
    parts = []
    for x, y, z in ordered:
        cx = ox + (x - y) * dx
        cy = oy + (x + y) * dy - z * scale
        parts.append(_iso_cube(cx, cy, scale))
    return ''.join(parts)


def _angle_arc(cx, cy, r, start_deg, sweep_deg, stroke='#35684b', width='1.4'):
    f = clock_coordinate
    if abs(sweep_deg) >= 359.5:
        return f'<circle cx="{f(cx)}" cy="{f(cy)}" r="{f(r)}" fill="none" stroke="{stroke}" stroke-width="{width}"/>'
    a0 = math.radians(start_deg)
    a1 = math.radians(start_deg + sweep_deg)
    x0, y0 = cx + r * math.cos(a0), cy - r * math.sin(a0)
    x1, y1 = cx + r * math.cos(a1), cy - r * math.sin(a1)
    large = 1 if abs(sweep_deg) > 180 else 0
    sweep_flag = 0 if sweep_deg >= 0 else 1
    return f'<path d="M{f(x0)} {f(y0)} A{f(r)} {f(r)} 0 {large} {sweep_flag} {f(x1)} {f(y1)}" fill="none" stroke="{stroke}" stroke-width="{width}"/>'


def _right_angle_marker(cx, cy, base_deg, size=9.0, stroke='#548dab', width='0.9'):
    f = clock_coordinate
    r0 = math.radians(base_deg)
    r1 = math.radians(base_deg + 90.0)
    u0x, u0y = math.cos(r0), -math.sin(r0)
    u1x, u1y = math.cos(r1), -math.sin(r1)
    p1 = f'{f(cx + size * u0x)},{f(cy + size * u0y)}'
    p2 = f'{f(cx + size * (u0x + u1x))},{f(cy + size * (u0y + u1y))}'
    p3 = f'{f(cx + size * u1x)},{f(cy + size * u1y)}'
    return f'<polyline points="{p1} {p2} {p3}" fill="none" stroke="{stroke}" stroke-width="{width}"/>'


def _solid_silhouette(solid, cx, cy):
    f = clock_coordinate
    if solid in ('sphere', 'smooth ball'):
        return (
            f'<circle cx="{f(cx)}" cy="{f(cy)}" r="16" fill="#a8d2c0" stroke="#254b3a" stroke-width="1.4"/>'
            f'<ellipse cx="{f(cx)}" cy="{f(cy)}" rx="16" ry="5" fill="none" stroke="#254b3a" stroke-width="0.7" stroke-dasharray="2,2"/>'
            f'<circle cx="{f(cx-5)}" cy="{f(cy-5)}" r="3" fill="white"/>'
        )
    if solid == 'cube':
        return _iso_cube(cx, cy + 2, 14)
    if solid == 'rectangular prism':
        top = f'{f(cx-12)},{f(cy-8)} {f(cx+8)},{f(cy-16)} {f(cx+20)},{f(cy-10)} {f(cx)},{f(cy-2)}'
        left = f'{f(cx-12)},{f(cy-8)} {f(cx)},{f(cy-2)} {f(cx)},{f(cy+14)} {f(cx-12)},{f(cy+8)}'
        right = f'{f(cx)},{f(cy-2)} {f(cx+20)},{f(cy-10)} {f(cx+20)},{f(cy+6)} {f(cx)},{f(cy+14)}'
        return (
            f'<polygon points="{top}" fill="#a8d2c0" stroke="#254b3a" stroke-width="1.2"/>'
            f'<polygon points="{left}" fill="#548dab" stroke="#254b3a" stroke-width="1.2"/>'
            f'<polygon points="{right}" fill="#35684b" stroke="#254b3a" stroke-width="1.2"/>'
        )
    if solid == 'cylinder':
        return (
            f'<path d="M{f(cx-13)} {f(cy-10)} V{f(cy+10)} A13 5 0 0 0 {f(cx+13)} {f(cy+10)} V{f(cy-10)} Z" fill="#548dab" stroke="#254b3a" stroke-width="1.2"/>'
            f'<ellipse cx="{f(cx)}" cy="{f(cy-10)}" rx="13" ry="5" fill="#a8d2c0" stroke="#254b3a" stroke-width="1.2"/>'
        )
    if solid == 'cone':
        return (
            f'<path d="M{f(cx)} {f(cy-16)} L{f(cx-14)} {f(cy+10)} A14 5 0 0 0 {f(cx+14)} {f(cy+10)} Z" fill="#548dab" stroke="#254b3a" stroke-width="1.2"/>'
            f'<ellipse cx="{f(cx)}" cy="{f(cy+10)}" rx="14" ry="5" fill="none" stroke="#254b3a" stroke-width="0.8" stroke-dasharray="2,2"/>'
        )
    raise Unsupported(f'Unsupported solid: {solid}')


def visual(v):
    f = clock_coordinate
    kind = v['kind']
    if kind == 'svg':
        return asset(v['svg'])
    body = ''
    view = v.get('view_box', [0, 0, 100, 100])
    if kind == 'object_set':
        body = _object_set_body(v)
    elif kind == 'polygon':
        body = '<polygon points="' + ' '.join(f'{x},{y}' for x,y in v['vertices']) + '" fill="#a8d2c0" stroke="#254b3a" stroke-width="2"/>'
    elif kind == 'circle':
        body = f'<circle cx="{v["centre"][0]}" cy="{v["centre"][1]}" r="{v["radius"]}" fill="#a8d2c0" stroke="#254b3a"/>'
    elif kind == 'analogue_clock':
        # Angles are the supplied geometry; labels never disclose the digital answer.
        body = '<circle cx="50" cy="50" r="46" fill="white" stroke="#254b3a"/>'
        for n in v['dial_labels']:
            a = n * math.pi / 6
            body += f'<text x="{clock_coordinate(50+38*math.sin(a))}" y="{clock_coordinate(53-38*math.cos(a))}" font-size="8" text-anchor="middle">{n}</text>'
        for key, length in [('hour',26),('minute',38)]:
            a = v[f'{key}_angle_degrees']*math.pi/180
            body += f'<line x1="50" y1="50" x2="{clock_coordinate(50+length*math.sin(a))}" y2="{clock_coordinate(50-length*math.cos(a))}" stroke="#254b3a" stroke-width="2"/>'
    elif kind in ('ten_frame', 'ten_frames', 'hundred_grid', 'array'):
        if kind == 'array':
            rows, cols = v['rows'], v['columns']; filled = set(range(rows*cols))
        elif kind == 'ten_frames':
            rows, cols = len(v['frames'])*3, 5
            filled = {f_idx*15+c for f_idx, frame in enumerate(v['frames']) for c in frame['occupied_cells']}
        else:
            rows, cols = v['rows'], v['columns']; filled = set(v.get('occupied_cells', v.get('shaded_cells', [])))
        view = [0,0,cols*12,rows*12]
        for i in range(rows*cols):
            x,y = (i%cols)*12, (i//cols)*12
            if kind != 'array': body += f'<rect x="{x}" y="{y}" width="12" height="12" fill="white" stroke="#254b3a" stroke-width="0.5"/>'
            if i in filled: body += f'<circle cx="{x+6}" cy="{y+6}" r="4" fill="#35684b"/>'
    elif kind in ('fraction_strip', 'partitioned_strip'):
        divisions = v.get('division_positions') or list(range(v['equal_parts']+1))
        total = divisions[-1]
        shaded = v['shaded_parts']; shaded = set(range(shaded)) if isinstance(shaded,int) else set(shaded)
        for n,(a,b) in enumerate(zip(divisions,divisions[1:])):
            body += f'<rect x="{a/total*96+2}" y="30" width="{(b-a)/total*96}" height="30" fill="{ "#35684b" if n in shaded else "white"}" stroke="#254b3a" stroke-width="0.3"/>'
    elif kind == 'number_line':
        lo = parse_num(v.get('minimum', v.get('min', 0)))
        hi = parse_num(v.get('maximum', v.get('max', 10)))
        step = parse_num(v.get('step', v.get('tick_step', 1)))
        span = max(hi - lo, 1e-9)
        view = [0, 0, 240, 70]
        x0, x1, y = 20.0, 220.0, 38.0
        body = f'<line x1="{f(x0)}" y1="{f(y)}" x2="{f(x1)}" y2="{f(y)}" stroke="#254b3a" stroke-width="1.8"/>'
        n_ticks = int(round(span / step))
        major_every = 10 if n_ticks > 25 else 5 if n_ticks > 15 else 1
        labels_map = {str(k): str(val) for k, val in v.get('labels', {}).items()}
        labelled_vals = [parse_num(lv) for lv in v.get('labelled_values', [])]
        for idx in range(n_ticks + 1):
            val = lo + idx * step
            tx = x0 + (val - lo) / span * (x1 - x0)
            is_major = (idx % major_every == 0) or (idx == n_ticks)
            th = 6 if is_major else 3
            body += f'<line x1="{f(tx)}" y1="{f(y-th)}" x2="{f(tx)}" y2="{f(y+th)}" stroke="#254b3a" stroke-width="{1.2 if is_major else 0.7}"/>'
            key_int = str(int(round(val))) if abs(val - round(val)) < 1e-9 else f(val)
            lbl = None
            if labels_map:
                lbl = labels_map.get(key_int)
            elif labelled_vals:
                if any(abs(val - lv) < 1e-6 for lv in labelled_vals):
                    lbl = key_int
            elif v.get('label_endpoints') and idx in (0, n_ticks):
                lbl = key_int
            if lbl is not None:
                body += f'<text x="{f(tx)}" y="{f(y+18)}" font-size="9" text-anchor="middle" fill="#254b3a">{escape(lbl)}</text>'
        if 'target_tick' in v:
            tval = parse_num(v['target_tick'])
            tx = x0 + (tval - lo) / span * (x1 - x0)
            body += f'<circle cx="{f(tx)}" cy="{f(y)}" r="3.5" fill="#c76b50"/>'
            body += f'<text x="{f(tx)}" y="{f(y-10)}" font-size="10" font-weight="bold" text-anchor="middle" fill="#c76b50">{escape(str(v.get("target_label", "?")))}</text>'
        for pt in v.get('points', []):
            pval = parse_num(pt['value'])
            px = x0 + (pval - lo) / span * (x1 - x0)
            body += f'<circle cx="{f(px)}" cy="{f(y)}" r="3.5" fill="#c76b50"/>'
            plabel = str(pt.get('label', ''))
            if v.get('show_point_value') and 'value' in pt:
                plabel = f'{plabel} ({pt["value"]})'.strip()
            if plabel:
                body += f'<text x="{f(px)}" y="{f(y-10)}" font-size="9" font-weight="bold" text-anchor="middle" fill="#c76b50">{escape(plabel)}</text>'
    elif kind in ('separate_groups', 'labelled_groups'):
        groups = v['groups']
        n = len(groups)
        pad = 6
        panel_w = 104
        panel_h = 108 if kind == 'labelled_groups' else 96
        view = [0, 0, n * panel_w + (n + 1) * pad, panel_h + 2 * pad]
        for idx, g in enumerate(groups):
            gx = pad + idx * (panel_w + pad)
            gy = pad
            body += f'<rect x="{gx}" y="{gy}" width="{panel_w}" height="{panel_h}" rx="6" fill="#f4f7f5" stroke="#254b3a" stroke-width="1"/>'
            y_off = gy + 16 if kind == 'labelled_groups' else gy + 4
            if kind == 'labelled_groups' and g.get('label'):
                body += f'<text x="{gx + panel_w / 2}" y="{gy + 13}" font-size="9" font-weight="bold" text-anchor="middle" fill="#254b3a">{escape(str(g["label"]))}</text>'
            body += f'<g transform="translate({gx + 2} {y_off})">{_object_set_body(g)}</g>'
    elif kind == 'object_graph':
        rows = v['rows']
        unit = max(1, int(v.get('one_icon_represents', 1)))
        max_icons = max((int(round(cnt / unit)) for _, cnt in rows), default=1)
        left_w = 56
        col_w = 16
        row_h = 20
        top_h = 22 if v.get('title') else 8
        width = max(140, left_w + max_icons * col_w + 18)
        height = top_h + len(rows) * row_h + 12
        view = [0, 0, width, height]
        if v.get('title'):
            body += f'<text x="{f(width/2)}" y="15" font-size="10" font-weight="bold" text-anchor="middle" fill="#254b3a">{escape(str(v["title"]))}</text>'
        body += f'<line x1="{left_w}" y1="{top_h}" x2="{left_w}" y2="{height-8}" stroke="#254b3a" stroke-width="1.2"/>'
        for r_idx, (label, count) in enumerate(rows):
            cy = top_h + r_idx * row_h + row_h / 2
            body += f'<text x="{left_w-6}" y="{f(cy+3)}" font-size="9" text-anchor="end" fill="#254b3a">{escape(str(label))}</text>'
            icons = int(round(count / unit))
            for i in range(icons):
                cx = left_w + 10 + i * col_w
                body += f'<circle cx="{cx}" cy="{f(cy)}" r="5" fill="#35684b" stroke="#254b3a" stroke-width="0.6"/>'
    elif kind == 'coordinate_grid':
        if 'x_labels' in v and 'y_labels' in v:
            xl = [str(x) for x in v['x_labels']]
            yl = [str(y) for y in v['y_labels']]
            cols, rows = len(xl), len(yl)
            cell = 20
            ox, oy = 26, 12
            view = [0, 0, ox + cols * cell + 14, oy + rows * cell + 24]
            up = v.get('row_direction', 'up') == 'up'
            for r in range(rows):
                for c in range(cols):
                    body += f'<rect x="{ox+c*cell}" y="{oy+r*cell}" width="{cell}" height="{cell}" fill="white" stroke="#254b3a" stroke-width="0.7"/>'
            for c, lab in enumerate(xl):
                body += f'<text x="{ox+c*cell+cell/2}" y="{oy+rows*cell+14}" font-size="9" text-anchor="middle" fill="#254b3a">{escape(lab)}</text>'
            for r, lab in enumerate(yl):
                ry = oy + ((rows - 1 - r) if up else r) * cell + cell / 2 + 3
                body += f'<text x="{ox-8}" y="{f(ry)}" font-size="9" text-anchor="end" fill="#254b3a">{escape(lab)}</text>'
            def _cell_center(code):
                m = re.match(r'^([A-Za-z]+)(\d+)$', str(code).strip())
                if not m or m.group(1) not in xl or m.group(2) not in yl:
                    return None
                ci = xl.index(m.group(1))
                ri = yl.index(m.group(2))
                ry_idx = (rows - 1 - ri) if up else ri
                return (ox + ci * cell + cell / 2, oy + ry_idx * cell + cell / 2)
            for key, color, tag in [('start_cell', '#35684b', 'S'), ('end_cell', '#c76b50', 'E')]:
                if v.get(key):
                    pt = _cell_center(v[key])
                    if pt:
                        body += f'<circle cx="{f(pt[0])}" cy="{f(pt[1])}" r="6" fill="{color}"/>'
                        body += f'<text x="{f(pt[0])}" y="{f(pt[1]+3)}" font-size="8" font-weight="bold" text-anchor="middle" fill="white">{tag}</text>'
        else:
            x0, x1 = v['x_range']
            y0, y1 = v['y_range']
            step = v.get('tick_step', 1)
            cols = max(1, int(round((x1 - x0) / step)))
            rows = max(1, int(round((y1 - y0) / step)))
            cell = 16
            ox, oy = 28, 14
            gw, gh = cols * cell, rows * cell
            view = [0, 0, ox + gw + 20, oy + gh + 28]
            for c in range(cols + 1):
                gx = ox + c * cell
                body += f'<line x1="{gx}" y1="{oy}" x2="{gx}" y2="{oy+gh}" stroke="#a8d2c0" stroke-width="0.7"/>'
                body += f'<text x="{gx}" y="{oy+gh+12}" font-size="7" text-anchor="middle" fill="#254b3a">{x0+c*step}</text>'
            for r in range(rows + 1):
                gy = oy + gh - r * cell
                body += f'<line x1="{ox}" y1="{gy}" x2="{ox+gw}" y2="{gy}" stroke="#a8d2c0" stroke-width="0.7"/>'
                body += f'<text x="{ox-6}" y="{gy+3}" font-size="7" text-anchor="end" fill="#254b3a">{y0+r*step}</text>'
            body += f'<line x1="{ox}" y1="{oy+gh}" x2="{ox+gw+6}" y2="{oy+gh}" stroke="#254b3a" stroke-width="1.4"/>'
            body += f'<line x1="{ox}" y1="{oy+gh}" x2="{ox}" y2="{oy-6}" stroke="#254b3a" stroke-width="1.4"/>'
            if v.get('x_label'):
                body += f'<text x="{ox+gw+12}" y="{oy+gh+3}" font-size="9" font-weight="bold" fill="#254b3a">{escape(str(v["x_label"]))}</text>'
            if v.get('y_label'):
                body += f'<text x="{ox-2}" y="{oy-8}" font-size="9" font-weight="bold" text-anchor="middle" fill="#254b3a">{escape(str(v["y_label"]))}</text>'
    elif kind == 'adjacent_angles':
        view = [0, 0, 180, 110]
        cx, cy, ray_len = 90.0, 92.0, 68.0
        base = float(v.get('baseline_direction_degrees', 0))
        total = float(v.get('total_degrees', 180))
        known = [float(a) for a in v.get('known_angles_degrees', [])]
        cur = base
        angles_to_draw = [base]
        for deg in known:
            cur += deg
            angles_to_draw.append(cur)
        angles_to_draw.append(base + total)
        for deg in angles_to_draw:
            rad = math.radians(deg)
            body += f'<line x1="{f(cx)}" y1="{f(cy)}" x2="{f(cx+ray_len*math.cos(rad))}" y2="{f(cy-ray_len*math.sin(rad))}" stroke="#254b3a" stroke-width="1.8"/>'
        if v.get('show_right_angle_marker'):
            body += _right_angle_marker(cx, cy, base, 10.0, '#254b3a', '1')
        cur = base
        for deg in known:
            body += _angle_arc(cx, cy, 24, cur, deg, '#35684b')
            mid = math.radians(cur + deg / 2)
            body += f'<text x="{f(cx+38*math.cos(mid))}" y="{f(cy-38*math.sin(mid)+3)}" font-size="9" text-anchor="middle" fill="#254b3a">{f(deg)}°</text>'
            cur += deg
        rem = base + total - cur
        if rem > 0.5:
            body += _angle_arc(cx, cy, 28, cur, rem, '#c76b50')
            mid = math.radians(cur + rem / 2)
            body += f'<text x="{f(cx+42*math.cos(mid))}" y="{f(cy-42*math.sin(mid)+3)}" font-size="10" font-weight="bold" text-anchor="middle" fill="#c76b50">{escape(str(v.get("missing_angle_label", "x")))}°</text>'
        body += f'<circle cx="{f(cx)}" cy="{f(cy)}" r="2.2" fill="#254b3a"/>'
    elif kind == 'angle':
        view = [0, 0, 140, 110]
        cx, cy, ray_len = 50.0, 86.0, 56.0
        base = float(v.get('baseline_degrees', 0))
        deg = float(v['degrees'])
        if v.get('right_angle_comparison_visible'):
            r90 = math.radians(base + 90)
            body += f'<line x1="{f(cx)}" y1="{f(cy)}" x2="{f(cx+48*math.cos(r90))}" y2="{f(cy-48*math.sin(r90))}" stroke="#548dab" stroke-width="1" stroke-dasharray="3,3"/>'
            body += _right_angle_marker(cx, cy, base, 9.0, '#548dab', '0.9')
        for a in (base, base + deg):
            rad = math.radians(a)
            body += f'<line x1="{f(cx)}" y1="{f(cy)}" x2="{f(cx+ray_len*math.cos(rad))}" y2="{f(cy-ray_len*math.sin(rad))}" stroke="#254b3a" stroke-width="2"/>'
        body += _angle_arc(cx, cy, 20, base, deg, '#c76b50', '1.6')
        if v.get('show_degree_label'):
            mid = math.radians(base + deg / 2)
            body += f'<text x="{f(cx+34*math.cos(mid))}" y="{f(cy-34*math.sin(mid)+3)}" font-size="9" text-anchor="middle" fill="#254b3a">{f(deg)}°</text>'
        body += f'<circle cx="{f(cx)}" cy="{f(cy)}" r="2.2" fill="#254b3a"/>'
    elif kind == 'angles_around_point':
        view = [0, 0, 160, 160]
        cx, cy, ray_len = 80.0, 80.0, 62.0
        eq = v.get('equal_sector_count')
        if eq:
            step = 360.0 / eq
            for i in range(eq):
                a = i * step
                rad = math.radians(a)
                body += f'<line x1="{f(cx)}" y1="{f(cy)}" x2="{f(cx+ray_len*math.cos(rad))}" y2="{f(cy-ray_len*math.sin(rad))}" stroke="#254b3a" stroke-width="1.6"/>'
                body += _angle_arc(cx, cy, 20, a, step, '#35684b')
                mid = math.radians(a + step / 2)
                lbl = str(v.get('missing_angle_label', 'x')) + '°'
                body += f'<text x="{f(cx+36*math.cos(mid))}" y="{f(cy-36*math.sin(mid)+3)}" font-size="9" font-weight="bold" text-anchor="middle" fill="#c76b50">{escape(lbl)}</text>'
        else:
            known = [float(a) for a in v.get('known_angles_degrees', [])]
            cur = 0.0
            for deg in known:
                rad = math.radians(cur)
                body += f'<line x1="{f(cx)}" y1="{f(cy)}" x2="{f(cx+ray_len*math.cos(rad))}" y2="{f(cy-ray_len*math.sin(rad))}" stroke="#254b3a" stroke-width="1.6"/>'
                body += _angle_arc(cx, cy, 22, cur, deg, '#35684b')
                mid = math.radians(cur + deg / 2)
                body += f'<text x="{f(cx+38*math.cos(mid))}" y="{f(cy-38*math.sin(mid)+3)}" font-size="9" text-anchor="middle" fill="#254b3a">{f(deg)}°</text>'
                cur += deg
            rad = math.radians(cur)
            body += f'<line x1="{f(cx)}" y1="{f(cy)}" x2="{f(cx+ray_len*math.cos(rad))}" y2="{f(cy-ray_len*math.sin(rad))}" stroke="#254b3a" stroke-width="1.6"/>'
            rem = float(v.get('full_turn_degrees', 360)) - cur
            if rem > 0.5:
                body += _angle_arc(cx, cy, 26, cur, rem, '#c76b50')
                mid = math.radians(cur + rem / 2)
                body += f'<text x="{f(cx+42*math.cos(mid))}" y="{f(cy-42*math.sin(mid)+3)}" font-size="10" font-weight="bold" text-anchor="middle" fill="#c76b50">{escape(str(v.get("missing_angle_label", "x")))}°</text>'
        body += f'<circle cx="{f(cx)}" cy="{f(cy)}" r="2.2" fill="#254b3a"/>'
    elif kind == 'intersecting_straight_lines':
        view = [0, 0, 160, 120]
        cx, cy, ray_len = 80.0, 60.0, 64.0
        d0, d1 = [float(a) for a in v['line_directions_degrees'][:2]]
        for d in (d0, d1):
            rad = math.radians(d)
            dx, dy = ray_len * math.cos(rad), ray_len * math.sin(rad)
            body += f'<line x1="{f(cx-dx)}" y1="{f(cy+dy)}" x2="{f(cx+dx)}" y2="{f(cy-dy)}" stroke="#254b3a" stroke-width="1.8"/>'
        known = float(v['known_angle_degrees'])
        body += _angle_arc(cx, cy, 20, d0, known, '#35684b')
        mid0 = math.radians(d0 + known / 2)
        body += f'<text x="{f(cx+36*math.cos(mid0))}" y="{f(cy-36*math.sin(mid0)+3)}" font-size="9" text-anchor="middle" fill="#254b3a">{f(known)}°</text>'
        if v.get('target_relationship') == 'vertically_opposite':
            t_start, t_sweep = d0 + 180.0, known
        else:
            t_start, t_sweep = d0 + known, 180.0 - known
        body += _angle_arc(cx, cy, 22, t_start, t_sweep, '#c76b50')
        mid1 = math.radians(t_start + t_sweep / 2)
        body += f'<text x="{f(cx+38*math.cos(mid1))}" y="{f(cy-38*math.sin(mid1)+3)}" font-size="10" font-weight="bold" text-anchor="middle" fill="#c76b50">{escape(str(v.get("missing_angle_label", "x")))}°</text>'
        body += f'<circle cx="{f(cx)}" cy="{f(cy)}" r="2.2" fill="#254b3a"/>'
    elif kind == 'line_segments':
        segs = v['segments']
        xs = [p[0] for seg in segs for p in (seg['start'], seg['end'])]
        ys = [p[1] for seg in segs for p in (seg['start'], seg['end'])]
        max_x = max(xs + [80]) + 18
        max_y = max(ys + [60]) + 18
        view = [0, 0, max_x, max_y]
        if 'common_baseline_x' in v:
            bx = v['common_baseline_x']
            body += f'<line x1="{bx}" y1="6" x2="{bx}" y2="{max_y-6}" stroke="#548dab" stroke-width="0.9" stroke-dasharray="3,2"/>'
        colors = ['#35684b', '#c76b50', '#548dab', '#b98c62']
        for idx, seg in enumerate(segs):
            sx, sy = seg['start']
            ex, ey = seg['end']
            col = colors[idx % len(colors)]
            body += f'<line x1="{sx}" y1="{sy}" x2="{ex}" y2="{ey}" stroke="{col}" stroke-width="4"/>'
            body += f'<circle cx="{sx}" cy="{sy}" r="2.2" fill="#254b3a"/><circle cx="{ex}" cy="{ey}" r="2.2" fill="#254b3a"/>'
            if seg.get('label'):
                body += f'<text x="{sx}" y="{sy-6}" font-size="8" font-weight="bold" fill="#254b3a">{escape(str(seg["label"]))}</text>'
    elif kind == 'queue':
        people = v['people_left_to_right']
        n = len(people)
        step = 38
        width = max(160, n * step + 48)
        view = [0, 0, width, 86]
        front_left = v.get('front_marker', v.get('facing', 'left')) == 'left'
        if front_left:
            body += '<polygon points="10,36 22,29 22,43" fill="#c76b50"/>'
            body += '<text x="16" y="18" font-size="8" font-weight="bold" text-anchor="middle" fill="#c76b50">Front</text>'
        else:
            body += f'<polygon points="{width-10},36 {width-22},29 {width-22},43" fill="#c76b50"/>'
            body += f'<text x="{width-16}" y="18" font-size="8" font-weight="bold" text-anchor="middle" fill="#c76b50">Front</text>'
        start_x = 40 if front_left else 28
        for idx, name in enumerate(people):
            px = start_x + idx * step
            body += f'<circle cx="{px}" cy="28" r="7" fill="#a8d2c0" stroke="#254b3a" stroke-width="1.2"/>'
            body += f'<rect x="{px-7}" y="37" width="14" height="18" rx="4" fill="#548dab" stroke="#254b3a" stroke-width="1.2"/>'
            if v.get('name_labels_visible', True):
                body += f'<text x="{px}" y="70" font-size="9" text-anchor="middle" fill="#254b3a">{escape(str(name))}</text>'
    elif kind == 'position_scene':
        bx, by, bw, bh = v['box_bounds']
        cx, cy = v['ball_centre']
        r = v['ball_radius']
        body = (
            f'<rect x="{bx}" y="{by}" width="{bw}" height="{bh}" fill="#a8d2c0" stroke="#254b3a" stroke-width="2"/>'
            f'<circle cx="{cx}" cy="{cy}" r="{r}" fill="#c76b50" stroke="#254b3a" stroke-width="1.2"/>'
        )
    elif kind == 'polygon_partition':
        verts = v['outer_vertices']
        rot = math.radians(float(v.get('rotation_degrees', 0)))
        def _rot(pt):
            return (pt[0] * math.cos(rot) - pt[1] * math.sin(rot), pt[0] * math.sin(rot) + pt[1] * math.cos(rot))
        rverts = [_rot(p) for p in verts]
        rsegs = [(_rot(a), _rot(b)) for a, b in v.get('internal_segments', [])]
        xs = [p[0] for p in rverts]
        ys = [p[1] for p in rverts]
        min_x, max_x = min(xs), max(xs)
        min_y, max_y = min(ys), max(ys)
        span = max(max_x - min_x, max_y - min_y, 1e-6)
        scale = 72.0 / span
        ox = 50.0 - (min_x + max_x) / 2.0 * scale
        oy = 50.0 + (min_y + max_y) / 2.0 * scale
        def _map(pt):
            return (ox + pt[0] * scale, oy - pt[1] * scale)
        pts_str = ' '.join(f'{f(x)},{f(y)}' for x, y in (_map(p) for p in rverts))
        body = f'<polygon points="{pts_str}" fill="#a8d2c0" stroke="#254b3a" stroke-width="2"/>'
        for a, b in rsegs:
            ax, ay = _map(a)
            bx, by = _map(b)
            body += f'<line x1="{f(ax)}" y1="{f(ay)}" x2="{f(bx)}" y2="{f(by)}" stroke="#254b3a" stroke-width="1.5" stroke-dasharray="3,2"/>'
    elif kind == 'partitioned_array':
        rows = v['rows']
        parts = v['column_partitions']
        total_c = sum(parts)
        ox, oy, w, h = 28.0, 24.0, 150.0, 62.0
        view = [0, 0, 196, 102]
        cur_x = ox
        fills = ['#a8d2c0', '#d8ece3', '#e4d8b4']
        for idx, p in enumerate(parts):
            pw = w * (p / total_c)
            body += f'<rect x="{f(cur_x)}" y="{f(oy)}" width="{f(pw)}" height="{f(h)}" fill="{fills[idx % len(fills)]}" stroke="#254b3a" stroke-width="1.4"/>'
            if v.get('show_count_labels', True):
                body += f'<text x="{f(cur_x + pw / 2)}" y="{f(oy - 6)}" font-size="10" font-weight="bold" text-anchor="middle" fill="#254b3a">{p}</text>'
            cur_x += pw
        if v.get('show_count_labels', True):
            body += f'<text x="{f(ox - 10)}" y="{f(oy + h / 2 + 4)}" font-size="10" font-weight="bold" text-anchor="end" fill="#254b3a">{rows}</text>'
    elif kind == 'strip_with_mark':
        length = float(v['length'])
        mark = float(v['mark'])
        view = [0, 0, 140, 44]
        x0, x1 = 12.0, 128.0
        mx = x0 + (mark / max(length, 1e-6)) * (x1 - x0)
        body = (
            f'<rect x="{f(x0)}" y="14" width="{f(x1-x0)}" height="16" fill="#a8d2c0" stroke="#254b3a" stroke-width="1.4"/>'
            f'<line x1="{f(mx)}" y1="8" x2="{f(mx)}" y2="36" stroke="#c76b50" stroke-width="2.6"/>'
        )
    elif kind == 'overlay_rectangles':
        rects = v['rectangles']
        max_w = max(r['width'] for r in rects)
        max_h = max(r['height'] for r in rects)
        scale = min(110.0 / max(max_w, 1), 76.0 / max(max_h, 1))
        view = [0, 0, 150, 106]
        cx, cy = 75.0, 53.0
        ordered = sorted(rects, key=lambda r: r['width'] * r['height'], reverse=True)
        styles = [('#a8d2c0', '#254b3a', ''), ('none', '#c76b50', '4,2'), ('none', '#548dab', '2,2')]
        for idx, r in enumerate(ordered):
            rw, rh = r['width'] * scale, r['height'] * scale
            rx = cx - rw / 2 if v.get('centred', True) else 20.0
            ry = cy - rh / 2 if v.get('centred', True) else 15.0
            fill, stroke, dash = styles[idx % len(styles)]
            dash_attr = f' stroke-dasharray="{dash}"' if dash else ''
            body += f'<rect x="{f(rx)}" y="{f(ry)}" width="{f(rw)}" height="{f(rh)}" fill="{fill}" stroke="{stroke}" stroke-width="1.8"{dash_attr}/>'
            if r.get('label'):
                body += f'<text x="{f(rx+5)}" y="{f(ry+12)}" font-size="9" font-weight="bold" fill="{stroke}">{escape(str(r["label"]))}</text>'
    elif kind == 'solid_comparison':
        models = v['models']
        n = len(models)
        slot_w = 64
        view = [0, 0, n * slot_w + 12, 76]
        for idx, m in enumerate(models):
            cx = 6 + idx * slot_w + slot_w / 2
            body += f'<rect x="{6+idx*slot_w+3}" y="6" width="{slot_w-6}" height="64" rx="5" fill="#f4f7f5" stroke="#a8d2c0" stroke-width="1"/>'
            body += _solid_silhouette(m['solid'], cx, 38)
            if v.get('model_names_visible'):
                body += f'<text x="{f(cx)}" y="66" font-size="7" text-anchor="middle" fill="#254b3a">{escape(str(m["solid"]))}</text>'
    elif kind == 'block_models':
        models = v['models']
        n = len(models)
        panel_w = 110
        view = [0, 0, n * panel_w + 12, 114]
        for idx, m in enumerate(models):
            pos = m['cube_positions']
            xs = [p[0] - p[1] for p in pos]
            ys = [p[0] + p[1] for p in pos]
            zs = [p[2] for p in pos]
            span = max(max(xs) - min(xs) + 2, max(ys) - min(ys) + max(zs) + 2, 4)
            scale = min(14.0, 56.0 / span)
            px = 6 + idx * panel_w
            body += f'<rect x="{px+3}" y="6" width="{panel_w-6}" height="102" rx="5" fill="#f4f7f5" stroke="#a8d2c0" stroke-width="1"/>'
            ox = px + panel_w / 2 - ((min(xs) + max(xs)) / 2) * scale * 0.8660254
            oy = 76 + (min(zs) * scale / 2) - ((min(ys) + max(ys)) / 2) * scale * 0.25
            body += _render_cube_cluster(pos, ox, oy, scale)
            if m.get('label'):
                body += f'<text x="{px + panel_w / 2}" y="102" font-size="9" font-weight="bold" text-anchor="middle" fill="#254b3a">{escape(str(m["label"]))}</text>'
    elif kind == 'packed_cuboid':
        rows, cols, layers = v['rows'], v['columns'], v['layers']
        pos = [(c, r, l) for c in range(cols) for r in range(rows) for l in range(layers)]
        span = max(cols + rows, layers + max(cols, rows), 3)
        scale = min(15.0, 68.0 / span)
        view = [0, 0, 150, 120]
        ox = 75.0 - (cols - rows) * scale * 0.4330127
        oy = 86.0 - (cols + rows) * scale * 0.25 + layers * scale * 0.35
        body = _render_cube_cluster(pos, ox, oy, scale)
    elif kind == 'wireframe_solid':
        dx_dim, dy_dim, dz_dim = [float(d) for d in v.get('dimensions', [3, 3, 3])]
        rx_deg, ry_deg, rz_deg = [float(a) for a in v.get('rotation_degrees', [15, 25, 0])]
        # Ensure a clear 3D oblique view even when rotation_degrees has zero pitch.
        pitch = math.radians(rx_deg if abs(rx_deg) >= 8 else 22.0)
        yaw = math.radians(ry_deg if abs(ry_deg) >= 8 else 30.0)
        corners = [
            (sx * dx_dim / 2, sy * dy_dim / 2, sz * dz_dim / 2)
            for sx in (-1, 1) for sy in (-1, 1) for sz in (-1, 1)
        ]
        def _proj(pt):
            x, y, z = pt
            x1 = x * math.cos(yaw) + z * math.sin(yaw)
            z1 = -x * math.sin(yaw) + z * math.cos(yaw)
            y2 = y * math.cos(pitch) - z1 * math.sin(pitch)
            z2 = y * math.sin(pitch) + z1 * math.cos(pitch)
            return (x1, y2, z2)
        proj = [_proj(c) for c in corners]
        span = max(max(abs(p[0]) for p in proj), max(abs(p[1]) for p in proj), 1e-6)
        scale = 38.0 / span
        view = [0, 0, 120, 120]
        pts2 = [(60.0 + p[0] * scale, 60.0 - p[1] * scale, p[2]) for p in proj]
        back_idx = min(range(8), key=lambda idx: pts2[idx][2])
        edges = [(0,1),(0,2),(0,4),(1,3),(1,5),(2,3),(2,6),(3,7),(4,5),(4,6),(5,7),(6,7)]
        for a, b in edges:
            hidden = (a == back_idx or b == back_idx) and v.get('show_hidden_edges', True)
            dash = ' stroke-dasharray="3,2"' if hidden else ''
            sw = '1' if hidden else '1.8'
            col = '#548dab' if hidden else '#254b3a'
            body += f'<line x1="{f(pts2[a][0])}" y1="{f(pts2[a][1])}" x2="{f(pts2[b][0])}" y2="{f(pts2[b][1])}" stroke="{col}" stroke-width="{sw}"{dash}/>'
        for px, py, _ in pts2:
            body += f'<circle cx="{f(px)}" cy="{f(py)}" r="2" fill="#35684b"/>'
    elif kind == 'grid_map':
        rows, cols = v['rows'], v['columns']
        cell = 34
        ox, oy = 8, 8
        view = [0, 0, cols * cell + 16, rows * cell + 16]
        down = v.get('row_direction', 'down') == 'down'
        for r in range(rows):
            for c in range(cols):
                body += f'<rect x="{ox+c*cell}" y="{oy+r*cell}" width="{cell}" height="{cell}" fill="white" stroke="#254b3a" stroke-width="1"/>'
        for cell_item in v.get('cells', []):
            c = cell_item['column']
            r = cell_item['row'] if down else (rows - 1 - cell_item['row'])
            cx = ox + c * cell + cell / 2
            cy = oy + r * cell + cell / 2 + 3
            body += f'<text x="{f(cx)}" y="{f(cy)}" font-size="8" font-weight="bold" text-anchor="middle" fill="#35684b">{escape(str(cell_item["label"]))}</text>'
    elif kind == 'labelled_area_grids':
        grids = v['grids']
        cell = 14
        gap = 16
        max_r = max(g['rows'] for g in grids)
        total_w = sum(g['columns'] * cell for g in grids) + gap * (len(grids) + 1)
        height = max_r * cell + 34
        view = [0, 0, total_w, height]
        cur_x = gap
        for g in grids:
            gw = g['columns'] * cell
            for r in range(g['rows']):
                for c in range(g['columns']):
                    body += f'<rect x="{cur_x+c*cell}" y="{20+r*cell}" width="{cell}" height="{cell}" fill="#a8d2c0" stroke="#254b3a" stroke-width="0.9"/>'
            if g.get('label'):
                body += f'<text x="{cur_x + gw / 2}" y="13" font-size="9" font-weight="bold" text-anchor="middle" fill="#254b3a">{escape(str(g["label"]))}</text>'
            cur_x += gw + gap
    elif kind == 'labelled_counters':
        items = v['items']
        cols = min(6, max(1, len(items)))
        rows = (len(items) + cols - 1) // cols
        cell = 24
        view = [0, 0, cols * cell + 16, rows * cell + 16]
        palette = {'A': '#35684b', 'B': '#548dab', 'C': '#c76b50', 'D': '#b98c62'}
        for idx, it in enumerate(items):
            r, c = divmod(idx, cols)
            cx, cy = 8 + c * cell + cell / 2, 8 + r * cell + cell / 2
            lbl = str(it['label'])
            col = palette.get(lbl, '#35684b')
            body += f'<circle cx="{f(cx)}" cy="{f(cy)}" r="9" fill="{col}" stroke="#254b3a" stroke-width="0.9"/>'
            body += f'<text x="{f(cx)}" y="{f(cy+3)}" font-size="9" font-weight="bold" text-anchor="middle" fill="white">{escape(lbl)}</text>'
    elif kind == 'map':
        places = v['places']
        xs = [p['x'] for p in places]
        ys = [p['y'] for p in places]
        min_x, max_x = min(xs), max(xs)
        min_y, max_y = min(ys), max(ys)
        cols = max(1, max_x - min_x + 1)
        rows = max(1, max_y - min_y + 1)
        cell = 40
        ox, oy = 12, 12
        view = [0, 0, cols * cell + 24, rows * cell + 24]
        down = v.get('y_direction', 'down') == 'down'
        for r in range(rows):
            for c in range(cols):
                body += f'<rect x="{ox+c*cell}" y="{oy+r*cell}" width="{cell}" height="{cell}" fill="#f4f7f5" stroke="#a8d2c0" stroke-width="0.9"/>'
        for p in places:
            c = p['x'] - min_x
            r = (p['y'] - min_y) if down else (max_y - p['y'])
            cx = ox + c * cell + cell / 2
            cy = oy + r * cell + cell / 2
            body += f'<circle cx="{f(cx)}" cy="{f(cy-5)}" r="4" fill="#35684b"/>'
            body += f'<text x="{f(cx)}" y="{f(cy+9)}" font-size="8" font-weight="bold" text-anchor="middle" fill="#254b3a">{escape(str(p["label"]))}</text>'
    elif kind == 'square_target':
        side = v['side']
        cols = max(4, side + 2)
        cell = 18
        ox, oy = 10, 10
        view = [0, 0, cols * cell + 20, cols * cell + 20]
        for r in range(cols):
            for c in range(cols):
                body += f'<rect x="{ox+c*cell}" y="{oy+r*cell}" width="{cell}" height="{cell}" fill="white" stroke="#a8d2c0" stroke-width="0.7"/>'
        body += f'<rect x="{ox+cell}" y="{oy+cell}" width="{side*cell}" height="{side*cell}" fill="#a8d2c0" stroke="#254b3a" stroke-width="2"/>'
    elif kind == 'square_tessellation':
        rows, cols = v['rows'], v['columns']
        ts = float(v['tile_side'])
        hs = float(v['horizontal_spacing'])
        vs = float(v['vertical_spacing'])
        scale = 18.0 / max(ts, 1e-6)
        w = (cols - 1) * hs * scale + ts * scale
        h = (rows - 1) * vs * scale + ts * scale
        view = [0, 0, max(60, int(math.ceil(w + 20))), max(60, int(math.ceil(h + 20)))]
        for r in range(rows):
            for c in range(cols):
                x = 10.0 + c * hs * scale
                y = 10.0 + r * vs * scale
                body += f'<rect x="{f(x)}" y="{f(y)}" width="{f(ts*scale)}" height="{f(ts*scale)}" fill="#a8d2c0" stroke="#254b3a" stroke-width="1"/>'
    elif kind == 'column_graph':
        cats = v['categories']
        heights = v['bar_interval_heights']
        y_min = float(v.get('y_min', 0))
        y_step = float(v.get('y_step', 1))
        max_int = max(heights + [4]) + 1
        ox, oy, gw, gh = 34.0, 24.0, max(90.0, len(cats) * 36.0), 86.0
        view = [0, 0, int(ox + gw + 18), int(oy + gh + 26)]
        if v.get('title'):
            body += f'<text x="{f(ox+gw/2)}" y="14" font-size="9" font-weight="bold" text-anchor="middle" fill="#254b3a">{escape(str(v["title"]))}</text>'
        for i in range(max_int + 1):
            gy = oy + gh - (i / max_int) * gh
            body += f'<line x1="{f(ox)}" y1="{f(gy)}" x2="{f(ox+gw)}" y2="{f(gy)}" stroke="#a8d2c0" stroke-width="0.6"/>'
            body += f'<text x="{f(ox-5)}" y="{f(gy+3)}" font-size="8" text-anchor="end" fill="#254b3a">{f(y_min + i * y_step)}</text>'
        body += f'<line x1="{f(ox)}" y1="{f(oy)}" x2="{f(ox)}" y2="{f(oy+gh)}" stroke="#254b3a" stroke-width="1.3"/>'
        body += f'<line x1="{f(ox)}" y1="{f(oy+gh)}" x2="{f(ox+gw)}" y2="{f(oy+gh)}" stroke="#254b3a" stroke-width="1.3"/>'
        slot = gw / max(1, len(cats))
        bw = min(24.0, slot * 0.6)
        for idx, (cat, h_int) in enumerate(zip(cats, heights)):
            bh = (h_int / max_int) * gh
            bx = ox + idx * slot + (slot - bw) / 2
            body += f'<rect x="{f(bx)}" y="{f(oy+gh-bh)}" width="{f(bw)}" height="{f(bh)}" fill="#35684b" stroke="#254b3a" stroke-width="1"/>'
            body += f'<text x="{f(bx+bw/2)}" y="{f(oy+gh+14)}" font-size="9" text-anchor="middle" fill="#254b3a">{escape(str(cat))}</text>'
    elif kind == 'dot_plot':
        xvals = v['x_values']
        freqs = v['frequencies']
        max_f = max(freqs + [1])
        ox, step = 24.0, 28.0
        base_y = 16.0 + max_f * 14.0
        view = [0, 0, int(ox * 2 + max(1, len(xvals) - 1) * step), int(base_y + 24)]
        body = f'<line x1="{f(ox-10)}" y1="{f(base_y)}" x2="{f(ox+(len(xvals)-1)*step+10)}" y2="{f(base_y)}" stroke="#254b3a" stroke-width="1.4"/>'
        for idx, (xv, fr) in enumerate(zip(xvals, freqs)):
            px = ox + idx * step
            body += f'<line x1="{f(px)}" y1="{f(base_y-3)}" x2="{f(px)}" y2="{f(base_y+3)}" stroke="#254b3a" stroke-width="1"/>'
            body += f'<text x="{f(px)}" y="{f(base_y+14)}" font-size="9" text-anchor="middle" fill="#254b3a">{escape(str(xv))}</text>'
            for j in range(fr):
                body += f'<circle cx="{f(px)}" cy="{f(base_y-10-j*13)}" r="4.5" fill="#35684b"/>'
    elif kind == 'angle_comparison':
        angles = v['angles']
        max_arm = max(float(a.get('arm_length', 5)) for a in angles)
        n = len(angles)
        slot_w = 100
        view = [0, 0, n * slot_w + 10, 96]
        for idx, a in enumerate(angles):
            ox = 16 + idx * slot_w
            oy = 76.0
            arm = 24.0 + (float(a.get('arm_length', 5)) / max(max_arm, 1.0)) * 38.0
            deg = float(a['degrees'])
            rad = math.radians(deg)
            if v.get('right_angle_reference_visible'):
                body += f'<line x1="{f(ox)}" y1="{f(oy)}" x2="{f(ox)}" y2="{f(oy-42)}" stroke="#548dab" stroke-width="0.9" stroke-dasharray="3,2"/>'
            body += f'<line x1="{f(ox)}" y1="{f(oy)}" x2="{f(ox+arm)}" y2="{f(oy)}" stroke="#254b3a" stroke-width="1.8"/>'
            body += f'<line x1="{f(ox)}" y1="{f(oy)}" x2="{f(ox+arm*math.cos(rad))}" y2="{f(oy-arm*math.sin(rad))}" stroke="#254b3a" stroke-width="1.8"/>'
            body += _angle_arc(ox, oy, 14, 0, deg, '#c76b50')
            if a.get('label'):
                body += f'<text x="{f(ox+22)}" y="18" font-size="10" font-weight="bold" fill="#254b3a">{escape(str(a["label"]))}</text>'
            if v.get('degree_labels_visible'):
                mid = math.radians(deg / 2)
                body += f'<text x="{f(ox+26*math.cos(mid))}" y="{f(oy-26*math.sin(mid)+3)}" font-size="8" fill="#254b3a">{f(deg)}°</text>'
    elif kind == 'graduated_jug':
        lo, hi = float(v['min']), float(v['max'])
        minor = float(v['minor_interval'])
        label_every = max(1, int(v.get('label_every', 2)))
        level = float(v['liquid_level'])
        unit = str(v.get('unit', ''))
        view = [0, 0, 120, 140]
        jx, jy, jw, jh = 26.0, 18.0, 56.0, 108.0
        fill_h = max(0.0, min(1.0, (level - lo) / max(hi - lo, 1e-6))) * jh
        body = (
            f'<rect x="{f(jx)}" y="{f(jy+jh-fill_h)}" width="{f(jw)}" height="{f(fill_h)}" fill="#a8d2c0"/>'
            f'<rect x="{f(jx)}" y="{f(jy)}" width="{f(jw)}" height="{f(jh)}" fill="none" stroke="#254b3a" stroke-width="1.8"/>'
        )
        n_ticks = int(round((hi - lo) / minor))
        for idx in range(n_ticks + 1):
            val = lo + idx * minor
            ty = jy + jh - ((val - lo) / max(hi - lo, 1e-6)) * jh
            major = (idx % label_every == 0)
            tl = 10 if major else 5
            body += f'<line x1="{f(jx+jw-tl)}" y1="{f(ty)}" x2="{f(jx+jw)}" y2="{f(ty)}" stroke="#254b3a" stroke-width="{1.1 if major else 0.7}"/>'
            if major:
                lbl = str(int(round(val))) if abs(val - round(val)) < 1e-9 else f(val)
                body += f'<text x="{f(jx+jw+4)}" y="{f(ty+3)}" font-size="8" fill="#254b3a">{escape(lbl)}</text>'
        if unit:
            body += f'<text x="{f(jx+jw/2)}" y="12" font-size="9" font-weight="bold" text-anchor="middle" fill="#254b3a">{escape(unit)}</text>'
    elif kind == 'linear_mass_scale':
        lo, hi = float(v['min']), float(v['max'])
        minor = float(v['minor_interval'])
        label_every = max(1, int(v.get('label_every', 2)))
        ptr = float(v['pointer_value'])
        unit = str(v.get('unit', ''))
        view = [0, 0, 240, 74]
        x0, x1, y = 20.0, 220.0, 42.0
        body = f'<line x1="{f(x0)}" y1="{f(y)}" x2="{f(x1)}" y2="{f(y)}" stroke="#254b3a" stroke-width="1.8"/>'
        n_ticks = int(round((hi - lo) / minor))
        for idx in range(n_ticks + 1):
            val = lo + idx * minor
            tx = x0 + ((val - lo) / max(hi - lo, 1e-6)) * (x1 - x0)
            major = (idx % label_every == 0)
            th = 7 if major else 4
            body += f'<line x1="{f(tx)}" y1="{f(y-th)}" x2="{f(tx)}" y2="{f(y+th)}" stroke="#254b3a" stroke-width="{1.2 if major else 0.7}"/>'
            if major:
                lbl = str(int(round(val))) if abs(val - round(val)) < 1e-9 else f(val)
                body += f'<text x="{f(tx)}" y="{f(y+18)}" font-size="8" text-anchor="middle" fill="#254b3a">{escape(lbl)}</text>'
        px = x0 + ((ptr - lo) / max(hi - lo, 1e-6)) * (x1 - x0)
        body += f'<polygon points="{f(px)},{f(y-4)} {f(px-5)},{f(y-16)} {f(px+5)},{f(y-16)}" fill="#c76b50"/>'
        if unit:
            body += f'<text x="{f(x1)}" y="16" font-size="9" font-weight="bold" text-anchor="end" fill="#254b3a">{escape(unit)}</text>'
    elif kind == 'protractor':
        view = [0, 0, 200, 120]
        cx, cy, r = 100.0, 102.0, 82.0
        body = (
            f'<path d="M{f(cx-r)} {f(cy)} A{f(r)} {f(r)} 0 0 1 {f(cx+r)} {f(cy)} Z" fill="#f4f7f5" stroke="#254b3a" stroke-width="1.4"/>'
            f'<path d="M{f(cx-r*0.58)} {f(cy)} A{f(r*0.58)} {f(r*0.58)} 0 0 1 {f(cx+r*0.58)} {f(cy)}" fill="none" stroke="#a8d2c0" stroke-width="0.9"/>'
        )
        minor = int(v.get('minor_interval_degrees', 5))
        major = int(v.get('major_interval_degrees', 10))
        for deg in range(0, 181, minor):
            rad = math.radians(deg)
            is_maj = (deg % major == 0)
            r_in = r - (8 if is_maj else 4)
            body += f'<line x1="{f(cx+r_in*math.cos(rad))}" y1="{f(cy-r_in*math.sin(rad))}" x2="{f(cx+r*math.cos(rad))}" y2="{f(cy-r*math.sin(rad))}" stroke="#254b3a" stroke-width="{1.0 if is_maj else 0.5}"/>'
            if deg % 20 == 0:
                body += f'<text x="{f(cx+(r-16)*math.cos(rad))}" y="{f(cy-(r-16)*math.sin(rad)+2)}" font-size="6.5" text-anchor="middle" fill="#254b3a">{deg}</text>'
                if 'clockwise' in v.get('labelled_scales', []):
                    body += f'<text x="{f(cx+(r-28)*math.cos(rad))}" y="{f(cy-(r-28)*math.sin(rad)+2)}" font-size="5.5" text-anchor="middle" fill="#548dab">{180-deg}</text>'
        b_rad = math.radians(float(v.get('baseline_direction_degrees', 0)))
        r_rad = math.radians(float(v['ray_direction_degrees']))
        body += f'<line x1="{f(cx)}" y1="{f(cy)}" x2="{f(cx+(r+8)*math.cos(b_rad))}" y2="{f(cy-(r+8)*math.sin(b_rad))}" stroke="#254b3a" stroke-width="2"/>'
        body += f'<line x1="{f(cx)}" y1="{f(cy)}" x2="{f(cx+(r+8)*math.cos(r_rad))}" y2="{f(cy-(r+8)*math.sin(r_rad))}" stroke="#c76b50" stroke-width="2"/>'
        body += f'<circle cx="{f(cx)}" cy="{f(cy)}" r="2.5" fill="#254b3a"/>'
    elif kind == 'line_graph':
        pts = v['points']
        y_min, y_max, y_step = float(v['y_min']), float(v['y_max']), float(v['y_step'])
        ox, oy, gw, gh = 40.0, 18.0, 148.0, 86.0
        view = [0, 0, 206, 134]
        steps = max(1, int(round((y_max - y_min) / max(y_step, 1e-6))))
        for i in range(steps + 1):
            val = y_min + i * y_step
            gy = oy + gh - (val - y_min) / max(y_max - y_min, 1e-6) * gh
            body += f'<line x1="{f(ox)}" y1="{f(gy)}" x2="{f(ox+gw)}" y2="{f(gy)}" stroke="#a8d2c0" stroke-width="0.6"/>'
            body += f'<text x="{f(ox-5)}" y="{f(gy+3)}" font-size="7" text-anchor="end" fill="#254b3a">{f(val)}</text>'
        body += f'<line x1="{f(ox)}" y1="{f(oy)}" x2="{f(ox)}" y2="{f(oy+gh)}" stroke="#254b3a" stroke-width="1.3"/>'
        body += f'<line x1="{f(ox)}" y1="{f(oy+gh)}" x2="{f(ox+gw)}" y2="{f(oy+gh)}" stroke="#254b3a" stroke-width="1.3"/>'
        coords = []
        n = len(pts)
        for idx, (xl, yv) in enumerate(pts):
            px = ox + (idx / max(1, n - 1)) * (gw - 16) + 8 if n > 1 else ox + gw / 2
            py = oy + gh - (float(yv) - y_min) / max(y_max - y_min, 1e-6) * gh
            coords.append((px, py))
            body += f'<text x="{f(px)}" y="{f(oy+gh+12)}" font-size="7.5" text-anchor="middle" fill="#254b3a">{escape(str(xl))}</text>'
        body += '<polyline points="' + ' '.join(f'{f(x)},{f(y)}' for x, y in coords) + '" fill="none" stroke="#35684b" stroke-width="2"/>'
        for px, py in coords:
            body += f'<circle cx="{f(px)}" cy="{f(py)}" r="3" fill="#c76b50"/>'
        if v.get('x_label'):
            body += f'<text x="{f(ox+gw/2)}" y="128" font-size="8" font-weight="bold" text-anchor="middle" fill="#254b3a">{escape(str(v["x_label"]))}</text>'
        if v.get('y_label'):
            body += f'<text x="12" y="10" font-size="7.5" font-weight="bold" fill="#254b3a">{escape(str(v["y_label"]))}</text>'
    elif kind == 'triangle_with_altitude':
        verts = v['vertices']
        alt = v['altitude_endpoints']
        base = v['base_endpoints']
        all_pts = verts + alt + base
        xs = [p[0] for p in all_pts]
        ys = [p[1] for p in all_pts]
        min_x, max_x = min(xs), max(xs)
        min_y, max_y = min(ys), max(ys)
        scale = min(130.0 / max(max_x - min_x, 1e-6), 80.0 / max(max_y - min_y, 1e-6))
        view = [0, 0, 180, 124]
        ox = 90.0 - (min_x + max_x) / 2.0 * scale
        oy = 96.0 + min_y * scale
        def _mp(pt):
            return (ox + pt[0] * scale, oy - pt[1] * scale)
        tpts = [_mp(p) for p in verts]
        body = '<polygon points="' + ' '.join(f'{f(x)},{f(y)}' for x, y in tpts) + '" fill="#a8d2c0" stroke="#254b3a" stroke-width="1.8"/>'
        a0, a1 = _mp(alt[0]), _mp(alt[1])
        b0, b1 = _mp(base[0]), _mp(base[1])
        if v.get('extend_base_to_altitude'):
            body += f'<line x1="{f(b0[0])}" y1="{f(b0[1])}" x2="{f(a1[0])}" y2="{f(a1[1])}" stroke="#254b3a" stroke-width="1" stroke-dasharray="3,2"/>'
        body += f'<line x1="{f(a0[0])}" y1="{f(a0[1])}" x2="{f(a1[0])}" y2="{f(a1[1])}" stroke="#c76b50" stroke-width="1.5" stroke-dasharray="3,2"/>'
        if v.get('right_angle_marker_at'):
            rx, ry = _mp(v['right_angle_marker_at'])
            body += f'<rect x="{f(rx)}" y="{f(ry-8)}" width="8" height="8" fill="none" stroke="#c76b50" stroke-width="1"/>'
        if v.get('base_label'):
            body += f'<text x="{f((b0[0]+b1[0])/2)}" y="{f(max(b0[1],b1[1])+14)}" font-size="9" font-weight="bold" text-anchor="middle" fill="#254b3a">{escape(str(v["base_label"]))}</text>'
        if v.get('height_label'):
            body += f'<text x="{f((a0[0]+a1[0])/2+6)}" y="{f((a0[1]+a1[1])/2+3)}" font-size="9" font-weight="bold" fill="#c76b50">{escape(str(v["height_label"]))}</text>'
    elif kind == 'grouped_column_graph':
        cats = v['categories']
        series = v['series']
        y_min, y_max, y_step = float(v['y_min']), float(v['y_max']), float(v['y_step'])
        ox, oy, gw, gh = 36.0, 24.0, max(120.0, len(cats) * 48.0), 86.0
        view = [0, 0, int(ox + gw + 20), int(oy + gh + 30)]
        steps = max(1, int(round((y_max - y_min) / max(y_step, 1e-6))))
        for i in range(steps + 1):
            val = y_min + i * y_step
            gy = oy + gh - (val - y_min) / max(y_max - y_min, 1e-6) * gh
            body += f'<line x1="{f(ox)}" y1="{f(gy)}" x2="{f(ox+gw)}" y2="{f(gy)}" stroke="#a8d2c0" stroke-width="0.6"/>'
            body += f'<text x="{f(ox-5)}" y="{f(gy+3)}" font-size="7" text-anchor="end" fill="#254b3a">{f(val)}</text>'
        body += f'<line x1="{f(ox)}" y1="{f(oy)}" x2="{f(ox)}" y2="{f(oy+gh)}" stroke="#254b3a" stroke-width="1.3"/>'
        body += f'<line x1="{f(ox)}" y1="{f(oy+gh)}" x2="{f(ox+gw)}" y2="{f(oy+gh)}" stroke="#254b3a" stroke-width="1.3"/>'
        colors = ['#35684b', '#548dab', '#c76b50', '#e4b946']
        slot = gw / max(1, len(cats))
        bw = min(14.0, (slot * 0.7) / max(1, len(series)))
        for c_idx, cat in enumerate(cats):
            gx = ox + c_idx * slot + (slot - bw * len(series)) / 2
            for s_idx, ser in enumerate(series):
                val = float(ser['values'][c_idx])
                bh = max(0.0, (val - y_min) / max(y_max - y_min, 1e-6)) * gh
                bx = gx + s_idx * bw
                body += f'<rect x="{f(bx)}" y="{f(oy+gh-bh)}" width="{f(bw-1)}" height="{f(bh)}" fill="{colors[s_idx % len(colors)]}"/>'
            body += f'<text x="{f(ox + c_idx * slot + slot / 2)}" y="{f(oy+gh+13)}" font-size="8" text-anchor="middle" fill="#254b3a">{escape(str(cat))}</text>'
        if v.get('legend'):
            lx = ox + 4
            for s_idx, ser in enumerate(series):
                body += f'<rect x="{f(lx)}" y="7" width="8" height="8" fill="{colors[s_idx % len(colors)]}"/>'
                body += f'<text x="{f(lx+11)}" y="14" font-size="7.5" fill="#254b3a">{escape(str(ser["name"]))}</text>'
                lx += 54
        if v.get('y_label'):
            body += f'<text x="4" y="14" font-size="7.5" font-weight="bold" fill="#254b3a">{escape(str(v["y_label"]))}</text>'
    elif kind == 'capacity_transfer':
        fc = float(v['from_capacity_units'])
        tc = float(v['to_capacity_units'])
        rem = float(v.get('water_remaining_in_from_units', 0))
        max_c = max(fc, tc, 1.0)
        view = [0, 0, 160, 100]
        fh, th = 60.0 * (fc / max_c), 60.0 * (tc / max_c)
        rem_h = fh * (rem / max(fc, 1e-6))
        # From container (left) with remaining water
        body += f'<rect x="20" y="{f(76-rem_h)}" width="38" height="{f(rem_h)}" fill="#548dab"/>'
        body += f'<rect x="20" y="{f(76-fh)}" width="38" height="{f(fh)}" fill="none" stroke="#254b3a" stroke-width="1.8"/>'
        body += f'<text x="39" y="90" font-size="10" font-weight="bold" text-anchor="middle" fill="#254b3a">{escape(str(v.get("from_label", "A")))}</text>'
        # Arrow
        body += '<line x1="66" y1="48" x2="90" y2="48" stroke="#254b3a" stroke-width="1.5"/><polygon points="94,48 86,43 86,53" fill="#254b3a"/>'
        # To container (right), completely filled
        body += f'<rect x="102" y="{f(76-th)}" width="38" height="{f(th)}" fill="#548dab"/>'
        body += f'<rect x="102" y="{f(76-th)}" width="38" height="{f(th)}" fill="none" stroke="#254b3a" stroke-width="1.8"/>'
        body += f'<text x="121" y="90" font-size="10" font-weight="bold" text-anchor="middle" fill="#254b3a">{escape(str(v.get("to_label", "B")))}</text>'
    elif kind == 'unit_cube_prism':
        l, w, h = [int(d) for d in v['dimensions']]
        pos = [(x, y, z) for x in range(l) for y in range(w) for z in range(h)]
        span = max(l + w, h + max(l, w), 3)
        scale = min(14.0, 62.0 / span)
        view = [0, 0, 160, 126]
        ox = 80.0 - (l - w) * scale * 0.4330127
        oy = 88.0 - (l + w) * scale * 0.25 + h * scale * 0.35
        body = _render_cube_cluster(pos, ox, oy, scale)
        if v.get('view_directions_labelled'):
            body += '<text x="80" y="14" font-size="8" font-weight="bold" text-anchor="middle" fill="#254b3a">Top</text>'
            body += '<text x="26" y="114" font-size="8" font-weight="bold" text-anchor="middle" fill="#254b3a">Front</text>'
            body += '<text x="134" y="114" font-size="8" font-weight="bold" text-anchor="middle" fill="#254b3a">Side</text>'
    elif kind == 'digital_display':
        view = [0, 0, 140, 48]
        body = (
            '<rect x="6" y="6" width="128" height="36" rx="5" fill="#f4f7f5" stroke="#254b3a" stroke-width="1.8"/>'
            f'<text x="70" y="29" font-size="14" font-family="monospace" font-weight="bold" text-anchor="middle" fill="#254b3a">{escape(str(v["text"]))}</text>'
        )
    else:
        raise Unsupported(f'Renderer needed: {kind}')
    return asset('<svg xmlns="http://www.w3.org/2000/svg" viewBox="'+' '.join(map(str,view))+'">'+body+'</svg>')


def option(o, index):
    if o.get('audio') or o.get('text_display') is False or str(o.get('text_display','')).startswith('hidden'):
        raise Unsupported('Reviewed option audio needed')
    result = {'id': o['id'], 'label': o.get('text') or f'Picture {index+1}'}
    if 'visual_spec' in o:
        result['diagram'] = visual(o['visual_spec'])['assetId']
    if len(result['label']) > 120:
        raise Unsupported('Long option needs expanded control')
    return result


_PLURAL_UNITS = {
    'dots': 'dot', 'objects': 'object', 'groups': 'group', 'days': 'day',
    'counters': 'counter', 'tens': 'ten', 'ones': 'one', 'shells': 'shell',
    'squares': 'square', 'blocks': 'block', 'buttons': 'button',
    'apples': 'apple', 'stars': 'star', 'items': 'item', 'parts': 'part',
    'pieces': 'piece', 'shapes': 'shape', 'sides': 'side', 'angles': 'angle',
    'lines': 'line', 'cubes': 'cube', 'centimetres': 'centimetre',
    'metres': 'metre', 'minutes': 'minute', 'hours': 'hour', 'words': 'word',
    'letters': 'letter', 'sounds': 'sound', 'syllables': 'syllable',
}
_PLURAL_RE = re.compile(
    r'(?<![0-9.])\b1\s+(' + '|'.join(_PLURAL_UNITS) + r')\b', re.IGNORECASE
)
_MONTH_NAMES = [
    '', 'January', 'February', 'March', 'April', 'May', 'June',
    'July', 'August', 'September', 'October', 'November', 'December',
]


def clean_text(text):
    if not isinstance(text, str):
        return ''
    def _sub(match):
        word = match.group(1)
        singular = _PLURAL_UNITS[word.lower()]
        if word[0].isupper():
            singular = singular.capitalize()
        return f'1 {singular}'
    return _PLURAL_RE.sub(_sub, text).strip()


def _truncate(text, limit=500):
    text = re.sub(r'\s+', ' ', text).strip()
    if len(text) <= limit:
        return text
    cut = text[:limit - 1].rsplit(' ', 1)[0].rstrip(' ,;:')
    return cut + '…'


def _misconception_tip(skill):
    miscs = [m.strip() for m in skill.get('common_misconceptions', []) if isinstance(m, str) and m.strip()]
    if not miscs:
        return ''
    return f'Watch out for a common mistake: {miscs[0]}'


def build_hints(skill, item, interaction_kind, stimuli):
    early = skill.get('year') in ('K', '1', '2')
    name = skill.get('name', '').strip()
    name_low = name[0].lower() + name[1:] if name else 'this skill'
    focus = skill.get('focus_area', '').strip()
    strand = skill.get('strand', '').strip()
    stim_kinds = {s.get('kind') for s in stimuli}

    if 'diagram' in stim_kinds:
        cue = 'Look closely at the picture and read the question slowly' if early else 'Examine the diagram and read the question carefully'
    elif 'table' in stim_kinds:
        cue = 'Read the question and check each row and column in the table' if early else 'Read the question along with the headings and values in the table'
    elif 'passage' in stim_kinds:
        cue = 'Read the question and the short text again slowly' if early else 'Re-read the question and passage for the key clue'
    else:
        cue = 'Read the question slowly and notice the key words' if early else 'Identify the key information in the question'

    if early:
        hint1 = f'{cue}. This activity practises how to {name_low} ({focus}).'
    else:
        hint1 = f'{cue}. Use what you know about {focus} ({strand}) to {name_low}.'

    interaction_tip = {
        'single_choice': 'Compare each option and rule out the ones that do not fit.',
        'multi_choice': 'Check every option one by one, since more than one can be right.',
        'number_entry': 'Work out the number step by step, then check if your answer makes sense.',
        'text_entry': 'Check your spelling and wording carefully before submitting.',
        'order': 'Find what belongs first and last, then place the middle items.',
        'assign': 'Match the clearest items first, then check every group.',
        'workshop': 'Talk through the steps out loud with a grown-up and try it with everyday objects if helpful.',
    }.get(interaction_kind, 'Work step by step and check your answer.')

    misc_tip = _misconception_tip(skill)
    if misc_tip:
        hint2 = f'{misc_tip} {interaction_tip}'
    else:
        hint2 = f'{interaction_tip} Check your thinking against the goal: {name_low}.'

    return [_truncate(hint1, 500), _truncate(hint2, 500)]


def build_worked_example(skill, item, all_items, interaction_kind, stimuli):
    # Always use a skill-specific structured strategy guide so "Show me" never
    # reveals the answer to the current item or any other graded item in the skill.
    name = skill.get('name', '').strip()
    focus = skill.get('focus_area', '').strip()
    desc = (skill.get('description') or '').strip()
    stim_kinds = {s.get('kind') for s in stimuli}
    step1 = (
        'Look closely at the diagram and count or compare each feature'
        if 'diagram' in stim_kinds
        else 'Read the table headings and values carefully'
        if 'table' in stim_kinds
        else 'Read the short passage carefully and spot the key clue'
        if 'passage' in stim_kinds
        else 'Read the question carefully and spot the key clue'
    )
    step2 = {
        'single_choice': 'test each choice against the question',
        'multi_choice': 'check each choice separately to see which ones match',
        'number_entry': 'work out the value step by step and verify the unit or place value',
        'text_entry': 'say your answer aloud, then write it carefully',
        'order': 'find the starting item first, then compare the rest in order',
        'assign': 'group items by the shared rule and check each group',
        'workshop': 'model one small example together with a grown-up first',
    }.get(interaction_kind, 'work through the problem one step at a time')
    misc_tip = _misconception_tip(skill)
    guide = f'Strategy for {name} ({focus}): 1) {step1}. 2) Next, {step2}.'
    if misc_tip:
        guide += f' 3) {misc_tip}'
    elif desc:
        guide += f' 3) Goal: {desc}'
    return _truncate(guide, 500)


def _hidden_audio_scripts(source):
    scripts = []
    aud = source.get('audio')
    if isinstance(aud, dict) and aud.get('hide_transcript') and isinstance(aud.get('script'), str) and aud['script'].strip():
        scripts.append(aud['script'].strip().lower())
    for variant in source.get('audio_variants') or []:
        if isinstance(variant, dict) and variant.get('hide_transcript') and isinstance(variant.get('script'), str) and variant['script'].strip():
            scripts.append(variant['script'].strip().lower())
    return scripts


def workshop_stimuli(source, reason):
    stimuli = []
    hidden_scripts = _hidden_audio_scripts(source)
    for key in ['text', 'context_note', 'materials_note']:
        val = source.get(key)
        if isinstance(val, str) and val.strip():
            low = val.strip().lower()
            if key != 'context_note' and any(sc == low or (len(sc) >= 8 and sc in low) for sc in hidden_scripts):
                continue
            stimuli.append({'kind': 'passage' if key == 'text' else 'text', 'text': val.strip()[:12000]})
    if isinstance(source.get('materials'), list) and source['materials']:
        mats = ', '.join(str(m) for m in source['materials'] if str(m).strip())
        if mats:
            stimuli.append({'kind': 'text', 'text': f'Materials: {mats}'})
    if isinstance(source.get('comprehension_question'), str) and source['comprehension_question'].strip():
        stimuli.append({'kind': 'text', 'text': f'Discussion question: {source["comprehension_question"].strip()}'})
    if 'visual_spec' in source:
        try:
            diagram = visual(source['visual_spec'])
            if source['visual_spec'].get('brief_exposure_ms'):
                diagram['exposureMs'] = source['visual_spec']['brief_exposure_ms']
            stimuli.append(diagram)
        except Unsupported:
            pass
    if 'table' in source and isinstance(source['table'], dict):
        t = source['table']
        headers = t.get('headers') or t.get('columns')
        if headers and 'rows' in t:
            stimuli.append({'kind': 'table', 'headings': list(map(str, headers)), 'rows': [list(map(str, r)) for r in t['rows']]})
    if isinstance(source.get('map_key'), dict) and source['map_key']:
        stimuli.append({'kind': 'table', 'headings': ['Symbol', 'Place'], 'rows': [[str(k), str(v)] for k, v in source['map_key'].items()]})
    if isinstance(source.get('calendar'), dict):
        cal = source['calendar']
        m_idx = cal.get('month', 0)
        m_name = _MONTH_NAMES[m_idx] if isinstance(m_idx, int) and 1 <= m_idx <= 12 else str(m_idx)
        stimuli.append({
            'kind': 'text',
            'text': f'Calendar details: {m_name} {cal.get("year", "")} starts on {cal.get("first_weekday", "Monday")} and has {cal.get("days_in_month", 30)} days.',
        })
    if isinstance(source.get('grid'), dict):
        g = source['grid']
        cols = ', '.join(map(str, g.get('columns', [])))
        rows = ', '.join(map(str, g.get('rows', [])))
        if cols and rows:
            stimuli.append({'kind': 'text', 'text': f'Grid coordinates: columns {cols} and rows {rows}.'})
    if 'map_orientation' in source and 'start' in source:
        stimuli.append({'kind': 'text', 'text': f'Map note: {source["map_orientation"]}. Start at {source["start"]}.'})
    # Respect dictation/answer-leak rules: never expose hidden audio scripts or producer delivery text.
    if 'audio' in source or 'audio_variants' in source or 'audio' in (reason or '').lower():
        stimuli.append({
            'kind': 'text',
            'text': 'Grown-up guide: Recorded audio is not yet available for this listening activity. Speak a short matching prompt aloud together and talk through the response.',
        })
    return stimuli[:6]


def convert(skill, item, approved_audio=None):
    if item.get('type') == 'number_line':
        raise Unsupported('Interactive number-line placement needs tap control')
    score = item['scoring']; typ = score['type']; stimuli = []
    source = item.get('stimulus', {})
    approved_audio = approved_audio_assets() if approved_audio is None else approved_audio
    allowed_source = {'text','visual_spec','table','materials_note','materials','read_target_aloud','option_audio_allowed','preserve_line_breaks','context_note'}
    audio_id = None
    if 'audio' in source:
        candidate = audio_asset_id(source.get('audio'))
        if candidate and candidate in approved_audio:
            allowed_source.add('audio')
            audio_id = candidate
    forbidden = set(source) - allowed_source
    if forbidden:
        raise Unsupported('Media/control needed: ' + ', '.join(sorted(forbidden)))
    if audio_id:
        stimuli.append({'kind': 'audio', 'assetId': audio_id})
    hidden_scripts = _hidden_audio_scripts(source) if audio_id else []
    for key in ['text', 'context_note', 'materials_note']:
        if source.get(key):
            if not isinstance(source[key],str): raise Unsupported('Structured text needs renderer')
            low = source[key].strip().lower()
            if hidden_scripts and any(sc == low or (len(sc) >= 8 and sc in low) for sc in hidden_scripts):
                continue
            stimuli.append({'kind':'passage' if key=='text' else 'text','text':source[key]})
    if 'visual_spec' in source:
        diagram = visual(source['visual_spec'])
        if source['visual_spec'].get('brief_exposure_ms'):
            diagram['exposureMs'] = source['visual_spec']['brief_exposure_ms']
        stimuli.append(diagram)
    if 'table' in source:
        t = source['table']
        headers = t.get('headers') or t.get('columns') if isinstance(t, dict) else None
        if not isinstance(t,dict) or not headers or 'rows' not in t: raise Unsupported('Structured table needs renderer')
        stimuli.append({'kind':'table','headings':list(map(str,headers)),'rows':[list(map(str,r)) for r in t['rows']]})
    if typ in ('exact_option','exact_set'):
        options = [option(o,i) for i,o in enumerate(item['options'])]
        if typ == 'exact_option' and len(options) > 4:
            raise Unsupported('More than 4 options needs expanded control')
        interaction = {'kind':'single_choice' if typ=='exact_option' else 'multi_choice','options':options}
        answer = {'kind':'choice','choiceId':score['correct_option_id']} if typ=='exact_option' else {'kind':'choices','choiceIds':score['correct_option_ids']}
    elif typ == 'numeric':
        if score.get('tolerance',0) != 0: raise Unsupported('Numeric tolerance needs assessor')
        formats = item.get('input',{}).get('formats',['integer','decimal','fraction'])
        fmt = 'fraction' if 'fraction' in formats else 'decimal' if 'decimal' in formats else 'integer'
        interaction = {'kind':'number_entry','fields':[{'id':'value','label':'Your answer','format':fmt,'unit':str(item.get('input',{}).get('unit') or '')}]}
        answer = {'kind':'numbers','values':[{'fieldId':'value','value':str(score['value'])}], 'sourceScoring':score, 'sourceInput':item.get('input',{})}
    elif typ == 'exact':
        interaction = {'kind':'text_entry','label':'Your answer','maxLength':120}
        answer = {'kind':'text','value':score['accepted'][0], 'sourceScoring':score}
    elif typ == 'sequence':
        interaction = {'kind':'order','items':[option(o,i) for i,o in enumerate(item['items'])]}
        answer = {'kind':'order','itemIds':score['accepted_sequences'][0], 'acceptedSequences':score['accepted_sequences']}
    elif typ in ('mapping','constraints'):
        if 'items' not in item or 'categories' not in item: raise Unsupported('Matching control needs renderer')
        interaction = {'kind':'assign','items':[option(o,i) for i,o in enumerate(item['items'])], 'targets':[{'id':o['id'],'label':o['text']} for o in item['categories']], 'capacity':min(20,len(item['items']))}
        if typ == 'constraints':
            answer = {'rule':'counts','groupCounts':score['group_counts']}
        else:
            answer = {'kind':'assign','assignments':[{'objectId':k,'targetId':v} for k,v in score['mapping'].items()], 'acceptedMappings':score.get('accepted_mappings',[score['mapping']])}
    else:
        raise Unsupported('Human observation required' if typ=='rubric' else 'Geometry interaction/assessor needed')
    suggestion = item.get('visual_enhancement', {})
    if suggestion.get('recommended_mode') == 'optional_context_icon' and suggestion.get('icon_names'):
        name = suggestion['icon_names'][0]
        if name in json.loads((PACK/'icons-v1.json').read_text()):
            stimuli.append(asset(icon_svg(name)))
    return interaction, stimuli, answer


def build_audio_recording_plan(data, approved_audio):
    """Build a prioritized, deduplicated recording manifest for audio-blocked NSW items."""
    year_rank = {'K': 0, '1': 1, '2': 2, '3': 3, '4': 4, '5': 5, '6': 6}
    tier_for = lambda yr: 1 if yr == 'K' else (2 if yr in ('1', '2') else 3)
    records = {}
    blocked_items = set()

    def register(spec, kind, skill, item_id):
        aid = audio_asset_id(spec)
        if not aid:
            return
        blocked_items.add(item_id)
        yr = skill['year']
        rec = records.get(aid)
        if rec is None:
            delivery = str(spec.get('producer_delivery') or '').strip()
            note = str(spec.get('production_note') or '').strip()
            combined_note = f'{note}; {delivery}'.strip('; ') if delivery else note
            records[aid] = {
                'assetId': aid,
                'suggestedPath': f'/assets/learning/audio/{aid}.mp3',
                'kind': kind,
                'locale': str(spec.get('locale') or 'en-AU').strip(),
                'script': spec['script'].strip(),
                'productionNote': combined_note,
                'priorityTier': tier_for(yr),
                'earliestYear': yr,
                'skills': [skill['id']],
                'itemCount': 1,
                'reviewed': aid in approved_audio,
            }
        else:
            if year_rank[yr] < year_rank[rec['earliestYear']]:
                rec['earliestYear'] = yr
                rec['priorityTier'] = tier_for(yr)
            if rec['kind'] != kind:
                rec['kind'] = 'stimulus_and_option'
            if skill['id'] not in rec['skills']:
                rec['skills'].append(skill['id'])
            rec['itemCount'] += 1

    for s in data['skills']:
        for it in s['practice_items']:
            st = it.get('stimulus', {})
            if isinstance(st.get('audio'), dict):
                register(st['audio'], 'stimulus', s, it['id'])
            for variant in st.get('audio_variants') or []:
                if isinstance(variant, dict):
                    register(variant, 'stimulus', s, it['id'])
            for opt in it.get('options', []):
                if isinstance(opt.get('audio'), dict):
                    register(opt['audio'], 'option', s, it['id'])

    ordered = sorted(
        records.values(),
        key=lambda r: (r['priorityTier'], year_rank[r['earliestYear']], r['skills'][0], r['assetId']),
    )
    by_tier = collections.Counter(r['priorityTier'] for r in ordered)
    return {
        'schemaVersion': '1.0',
        'reviewStatus': 'pending',
        'releaseEnabled': False,
        'totalAudioItems': len(blocked_items),
        'uniqueRecordings': len(ordered),
        'reviewedRecordings': sum(1 for r in ordered if r['reviewed']),
        'byPriorityTier': {
            'tier1Kindergarten': by_tier[1],
            'tier2Years1To2': by_tier[2],
            'tier3Years3To6': by_tier[3],
        },
        'recordings': ordered,
    }


def build():
    raw = (PACK/'source-v1.json').read_bytes(); data = json.loads(raw)
    approved_audio = approved_audio_assets()
    nodes=[]; skills=[]; issues=[]; ids={s['id'] for s in data['skills']}
    assert len(ids)==len(data['skills'])==736
    for s in data['skills']:
        assert len(s['practice_items'])>=10
        assert set(s['prerequisites']) <= ids
        nodes.append({'id':s['id'],'subject':s['subject'],'objective':s['name'],'band':'Foundation' if s['year']=='K' else 'Year '+s['year'], 'prerequisites':s['prerequisites'], 'allowedRepresentations':s['representations'],'reviewStatus':'pending', 'learningResources':[{'title':r['title'],'url':r['url'],'provider':r['provider'],'audience':r['audience']} for r in s['learning_resources']]})
        exercises=[]
        for i in s['practice_items']:
            try:
                interaction,stimuli,answer = convert(s,i,approved_audio)
                reason=None
            except Unsupported as error:
                reason=str(error); issues.append({'skillId':s['id'],'itemId':i['id'],'reason':reason})
                interaction={'kind':'workshop','scaffold':'This activity needs a grown-up or materials that are not available on screen yet. Explore the skill together; finishing this activity does not assess ability.', 'rubric':['Discuss the question and choose accessible materials together.','Use support to explore the idea; this is not an independent assessment.']}
                if i['scoring']['type']=='rubric':
                    interaction['rubric']=[c['description'] for c in i['scoring']['criteria']][:6]
                stimuli=workshop_stimuli(i.get('stimulus',{}),reason); answer=None
            explanation = clean_text(i.get('explanation') or '') or 'Explore this task with a grown-up.'
            hints = build_hints(s, i, interaction['kind'], stimuli)
            worked_example = build_worked_example(s, i, s['practice_items'], interaction['kind'], stimuli)
            exercises.append({'id':i['id'],'facet':i.get('assessment_facet',s['focus_area']) if isinstance(i.get('assessment_facet',s['focus_area']),str) else s['focus_area'], 'difficultyRungs':[i.get('difficulty','core')], 'assessmentMode':'automatic' if answer is not None else 'human_review', 'limitations':[] if reason is None else [reason], 'items':[{'title':s['name'],'prompt':i['question'],'representation':i['type'],'stimuli':stimuli,'interaction':interaction,'answer':answer,'hints':hints,'workedExample':worked_example,'explanation':explanation, 'semanticId':i['item_fingerprint']}]})
        skills.append({'skillId':s['id'],'exercises':exercises})
    write(PACK/'graph-v1.json',{'nodes':nodes,'reviewStatus':'pending','releaseEnabled':False})
    write(PACK/'exercises-v1.json',{'schemaVersion':'1.0','reviewStatus':'pending','releaseEnabled':False,'skills':skills})
    write(PACK/'delivery-report-v1.json',{'sourceSha256':hashlib.sha256(raw).hexdigest(),'skills':len(nodes),'items':sum(len(s['exercises']) for s in skills),'automaticItems':sum(e['assessmentMode']=='automatic' for s in skills for e in s['exercises']),'supportedItems':len(issues),'limitations':issues})
    write(PACK/'audio-recording-plan-v1.json', build_audio_recording_plan(data, approved_audio))
    print(f'{len(nodes)} skills; {sum(len(s["exercises"]) for s in skills)} items; {len(issues)} explicit supported routes')

if __name__=='__main__': build()
