#!/usr/bin/env python3
"""Generate NSW curriculum audio MP3s from audio-recording-plan-v1.json via ElevenLabs.

Reads ELEVENLABS_API_KEY from the environment, synthesizes recordings into
frontend/public/assets/learning/audio/<assetId>.mp3, and updates
content/activities/audio-v1.json without writing hidden transcripts into the
frontend-imported manifest.
"""
import argparse
import concurrent.futures
import hashlib
import json
import os
import pathlib
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[1]
PLAN_PATH = ROOT / 'content/curriculum/nsw/audio-recording-plan-v1.json'
MANIFEST_PATH = ROOT / 'content/activities/audio-v1.json'
PUBLIC_DIR = ROOT / 'frontend/public'
AUDIO_ID_RE = re.compile(r'^ww-audio-[a-z0-9-]+$')
AUDIO_PATH_RE = re.compile(r'^/assets/learning/audio/[a-z0-9-]+\.(wav|mp3|ogg)$')

DEFAULT_VOICE_ID = 'XrExE9yKIg1WjnnlVkGX'  # Matilda (premade)
DEFAULT_MODEL_ID = 'eleven_multilingual_v2'
DEFAULT_OUTPUT_FORMAT = 'mp3_44100_64'
API_BASE = 'https://api.elevenlabs.io/v1/text-to-speech'


def voice_settings_for(record):
    """Tune ElevenLabs voice settings gently for early-childhood clarity and tone cues."""
    note = (record.get('productionNote') or '').lower()
    settings = {
        'stability': 0.55,
        'similarity_boost': 0.75,
        'style': 0.15,
        'use_speaker_boost': True,
        'speed': 0.94,
    }
    if any(word in note for word in ('mocking', 'insincere', 'excited', 'surprised', 'angry')):
        settings['stability'] = 0.35
        settings['style'] = 0.55
    elif any(word in note for word in ('uncertain', 'doubtful', 'hesitant')):
        settings['stability'] = 0.40
        settings['style'] = 0.35
        settings['speed'] = 0.90
    elif any(word in note for word in ('warm', 'sincere', 'gentle')):
        settings['stability'] = 0.60
        settings['style'] = 0.25
    elif any(word in note for word in ('slow', 'phoneme', 'sound', 'syllable')):
        settings['stability'] = 0.70
        settings['speed'] = 0.85
    return settings


def select_recordings(plan, tiers=None, kind='all', limit=None):
    """Filter recordings from the plan by priority tier, kind, and optional limit."""
    selected = []
    for rec in plan.get('recordings', []):
        if tiers and rec.get('priorityTier') not in tiers:
            continue
        rec_kind = rec.get('kind', '')
        if kind == 'stimulus' and 'stimulus' not in rec_kind:
            continue
        if kind == 'option' and 'option' not in rec_kind:
            continue
        selected.append(rec)
    if limit is not None:
        selected = selected[:limit]
    return selected


class QuotaExceeded(RuntimeError):
    pass


def synthesize_one(record, api_key, voice_id, model_id, output_format, timeout=60, max_retries=5):
    """Call ElevenLabs TTS for a single recording spec and return raw MP3 bytes."""
    url = f'{API_BASE}/{urllib.parse.quote(voice_id, safe="")}?{urllib.parse.urlencode({"output_format": output_format})}'
    payload = json.dumps({
        'text': record['script'],
        'model_id': model_id,
        'voice_settings': voice_settings_for(record),
    }).encode('utf-8')
    headers = {
        'xi-api-key': api_key,
        'Content-Type': 'application/json',
        'Accept': 'audio/mpeg',
    }
    for attempt in range(max_retries):
        req = urllib.request.Request(url, data=payload, headers=headers, method='POST')
        try:
            with urllib.request.urlopen(req, timeout=timeout) as resp:
                data = resp.read()
                if len(data) < 256:
                    raise RuntimeError(f'Unexpectedly short audio payload ({len(data)} bytes)')
                return data
        except urllib.error.HTTPError as err:
            body = err.read().decode('utf-8', errors='replace')[:300]
            if 'quota_exceeded' in body or 'detected_unusual_activity' in body or err.code == 402:
                raise QuotaExceeded(f'ElevenLabs HTTP {err.code} for {record["assetId"]}: {body}') from err
            if err.code in (409, 429, 500, 502, 503, 504) and attempt + 1 < max_retries:
                retry_after = err.headers.get('Retry-After') if err.headers else None
                delay = float(retry_after) if retry_after and retry_after.replace('.', '', 1).isdigit() else min(30.0, 2.0 ** attempt)
                time.sleep(delay)
                continue
            raise RuntimeError(f'ElevenLabs HTTP {err.code} for {record["assetId"]}: {body}') from err
        except urllib.error.URLError as err:
            if attempt + 1 < max_retries:
                time.sleep(min(30.0, 2.0 ** attempt))
                continue
            raise RuntimeError(f'Network error for {record["assetId"]}: {err}') from err
    raise RuntimeError(f'Exhausted retries for {record["assetId"]}')


def update_manifest(manifest_path, plan, voice_id, model_id, review_status='pending', public_dir=PUBLIC_DIR, selected_ids=None):
    """Sync audio-v1.json with existing MP3 files on disk without leaking scripts."""
    if manifest_path.is_file():
        manifest = json.loads(manifest_path.read_text())
    else:
        manifest = {'schemaVersion': '1.0', 'reviewStatus': 'pending', 'assets': [], 'limitations': []}

    existing = {a['id']: a for a in manifest.get('assets', []) if isinstance(a, dict) and 'id' in a}
    for rec in plan.get('recordings', []):
        aid = rec['assetId']
        rel_path = rec['suggestedPath']
        if not AUDIO_ID_RE.match(aid) or not AUDIO_PATH_RE.match(rel_path):
            continue
        file_path = public_dir / rel_path.lstrip('/')
        if not file_path.is_file() or file_path.stat().st_size < 256:
            continue
        raw = file_path.read_bytes()
        digest = hashlib.sha256(raw).hexdigest()
        prev = existing.get(aid, {})
        prev_status = prev.get('reviewStatus')
        in_scope = selected_ids is None or aid in selected_ids
        if not in_scope:
            status = prev_status if (prev_status in ('pending', 'reviewed') and prev.get('sha256') == digest) else 'pending'
        else:
            # Preserve an existing 'reviewed' status if the file bytes are unchanged.
            status = prev_status if (prev_status == 'reviewed' and prev.get('sha256') == digest) else review_status
        existing[aid] = {
            'id': aid,
            'path': rel_path,
            'reviewStatus': status,
            'locale': rec.get('locale', 'en-AU'),
            'voiceId': prev.get('voiceId', voice_id) if prev.get('sha256') == digest else voice_id,
            'modelId': prev.get('modelId', model_id) if prev.get('sha256') == digest else model_id,
            'sha256': digest,
            'bytes': len(raw),
        }

    ordered_assets = [existing[k] for k in sorted(existing)]
    reviewed_count = sum(1 for a in ordered_assets if a.get('reviewStatus') == 'reviewed')
    total_plan = len(plan.get('recordings', []))
    manifest['schemaVersion'] = '1.0'
    manifest['assets'] = ordered_assets
    if reviewed_count == 0:
        manifest['reviewStatus'] = 'pending'
        manifest['limitations'] = [
            f'{len(ordered_assets)} synthesized recording(s) generated and awaiting educator review; '
            'unreviewed listening and phoneme exercises remain on explicit human-supported routes.'
            if ordered_assets
            else 'No reviewed recordings are bundled. Listening and phoneme-production exercises use explicit human-supported routes.'
        ]
    elif reviewed_count < total_plan:
        manifest['reviewStatus'] = 'pending'
        manifest['limitations'] = [
            f'{reviewed_count} of {total_plan} planned recordings are reviewed; remaining exercises use explicit human-supported routes.'
        ]
    else:
        manifest['reviewStatus'] = 'reviewed'
        manifest['limitations'] = []

    manifest_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + '\n')
    return manifest


def parse_args(argv=None):
    parser = argparse.ArgumentParser(description='Generate NSW curriculum audio MP3s via ElevenLabs.')
    parser.add_argument('--plan', type=pathlib.Path, default=PLAN_PATH, help='Path to audio-recording-plan-v1.json')
    parser.add_argument('--manifest', type=pathlib.Path, default=MANIFEST_PATH, help='Path to content/activities/audio-v1.json')
    parser.add_argument('--voice-id', default=DEFAULT_VOICE_ID, help=f'ElevenLabs voice ID (default: {DEFAULT_VOICE_ID})')
    parser.add_argument('--model-id', default=DEFAULT_MODEL_ID, help=f'ElevenLabs model ID (default: {DEFAULT_MODEL_ID})')
    parser.add_argument('--output-format', default=DEFAULT_OUTPUT_FORMAT, help=f'ElevenLabs output_format (default: {DEFAULT_OUTPUT_FORMAT})')
    parser.add_argument('--tier', type=int, action='append', choices=[1, 2, 3], help='Priority tier(s) to generate (repeatable; default: all)')
    parser.add_argument('--kind', choices=['all', 'stimulus', 'option'], default='all', help='Recording kind filter (default: all)')
    parser.add_argument('--limit', type=int, default=None, help='Maximum recordings to process')
    parser.add_argument('--workers', type=int, default=4, help='Concurrent API requests (default: 4)')
    parser.add_argument('--delay', type=float, default=0.0, help='Seconds to wait between requests (default: 0)')
    parser.add_argument('--review-status', choices=['pending', 'reviewed'], default='pending', help='reviewStatus written to audio-v1.json (default: pending)')
    parser.add_argument('--force', action='store_true', help='Regenerate files even if already present on disk')
    parser.add_argument('--sync-manifest-only', action='store_true', help='Only update audio-v1.json for MP3s already on disk (no API calls)')
    parser.add_argument('--dry-run', action='store_true', help='Print planned work without calling ElevenLabs or writing files')
    return parser.parse_args(argv)


def _display_path(path):
    try:
        return str(path.resolve().relative_to(ROOT))
    except ValueError:
        return str(path)


def main(argv=None):
    args = parse_args(argv)
    if not args.output_format.startswith('mp3_'):
        raise SystemExit(f'Unsupported --output-format {args.output_format!r}: only mp3_* formats match .mp3 asset paths.')
    plan = json.loads(args.plan.read_text())
    recordings = select_recordings(plan, tiers=args.tier, kind=args.kind, limit=args.limit)
    selected_ids = {r['assetId'] for r in recordings}
    if args.sync_manifest_only:
        if args.dry_run:
            print(f'Dry run: would sync {_display_path(args.manifest)} for {len(selected_ids)} selected recording(s) (reviewStatus={args.review_status}).')
            return 0
        update_manifest(args.manifest, plan, args.voice_id, args.model_id, review_status=args.review_status, selected_ids=selected_ids)
        print(f'Synced {_display_path(args.manifest)} (reviewStatus={args.review_status}).')
        return 0

    todo = []
    skipped = 0
    for rec in recordings:
        rel_path = rec['suggestedPath']
        if not AUDIO_ID_RE.match(rec['assetId']) or not AUDIO_PATH_RE.match(rel_path):
            raise SystemExit(f'Refusing unsafe asset path/id: {rec["assetId"]} -> {rel_path}')
        dest = PUBLIC_DIR / rel_path.lstrip('/')
        if not args.force and dest.is_file() and dest.stat().st_size >= 256:
            skipped += 1
        else:
            todo.append((rec, dest))

    chars = sum(len(r['script']) for r, _ in todo)
    print(f'Selected {len(recordings)} recordings ({skipped} already on disk, {len(todo)} to generate, {chars:,} chars) with voice {args.voice_id}')
    if args.dry_run:
        return 0

    api_key = os.environ.get('ELEVENLABS_API_KEY', '').strip()
    if todo and not api_key:
        raise SystemExit('ELEVENLABS_API_KEY environment variable is required to generate missing recordings.')

    if todo:
        (PUBLIC_DIR / 'assets/learning/audio').mkdir(parents=True, exist_ok=True)
        generated = 0
        failed = []
        quota_hit = False

        def work(item):
            rec, dest = item
            audio_bytes = synthesize_one(rec, api_key, args.voice_id, args.model_id, args.output_format)
            tmp = dest.with_suffix(dest.suffix + '.tmp')
            tmp.write_bytes(audio_bytes)
            os.replace(tmp, dest)
            return rec['assetId'], len(audio_bytes)

        if args.workers <= 1 and args.delay > 0:
            for idx, item in enumerate(todo):
                if idx > 0:
                    time.sleep(args.delay)
                aid = item[0]['assetId']
                try:
                    _, nbytes = work(item)
                    generated += 1
                    if generated % 25 == 0 or generated == len(todo):
                        print(f'  generated {generated}/{len(todo)} (latest {aid}: {nbytes:,} bytes)', flush=True)
                except QuotaExceeded as exc:
                    quota_hit = True
                    print(f'  QUOTA REACHED at {aid}: {exc}', file=sys.stderr, flush=True)
                    break
                except Exception as exc:
                    failed.append((aid, str(exc)))
                    print(f'  ERROR {aid}: {exc}', file=sys.stderr, flush=True)
        else:
            with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, args.workers)) as pool:
                futures = {}
                for idx, item in enumerate(todo):
                    if idx > 0 and args.delay > 0:
                        time.sleep(args.delay)
                    futures[pool.submit(work, item)] = item[0]['assetId']
                for future in concurrent.futures.as_completed(futures):
                    aid = futures[future]
                    try:
                        _, nbytes = future.result()
                        generated += 1
                        if generated % 50 == 0 or generated == len(todo):
                            print(f'  generated {generated}/{len(todo)} (latest {aid}: {nbytes:,} bytes)', flush=True)
                    except QuotaExceeded as exc:
                        if not quota_hit:
                            quota_hit = True
                            print(f'  QUOTA REACHED at {aid}: {exc}', file=sys.stderr, flush=True)
                            for pending in futures:
                                pending.cancel()
                    except concurrent.futures.CancelledError:
                        pass
                    except Exception as exc:
                        failed.append((aid, str(exc)))
                        print(f'  ERROR {aid}: {exc}', file=sys.stderr, flush=True)

        update_manifest(args.manifest, plan, args.voice_id, args.model_id, review_status=args.review_status, selected_ids=selected_ids)
        if quota_hit:
            print(f'Stopped cleanly on quota after generating {generated} file(s); re-run later to resume.')
            return 0
        if failed:
            print(f'Completed with {len(failed)} failure(s); re-run to resume.', file=sys.stderr)
            return 1
    else:
        update_manifest(args.manifest, plan, args.voice_id, args.model_id, review_status=args.review_status, selected_ids=selected_ids)

    print(f'Updated {_display_path(args.manifest)} (reviewStatus={args.review_status}).')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
