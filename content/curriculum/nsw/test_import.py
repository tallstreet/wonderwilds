"""Integrity and delivery-boundary checks for the replacement, not curriculum approval."""
import hashlib
import importlib.util
import json
import math
import pathlib
import unittest
from unittest.mock import patch

ROOT = pathlib.Path(__file__).resolve().parents[3]
spec = importlib.util.spec_from_file_location('nsw_import', ROOT/'scripts/import-nsw-curriculum.py')
compiler = importlib.util.module_from_spec(spec)
spec.loader.exec_module(compiler)


class ReplacementTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.source = json.loads((compiler.PACK/'source-v1.json').read_text())
        cls.bank = json.loads((compiler.PACK/'exercises-v1.json').read_text())

    def test_inventory_and_fingerprints(self):
        self.assertEqual(len(self.source['skills']), 736)
        self.assertEqual(sum(len(s['practice_items']) for s in self.source['skills']), 8125)
        for skill in self.source['skills']:
            self.assertGreaterEqual(len({i['item_fingerprint'] for i in skill['practice_items']}), 10)
            self.assertTrue(skill['learning_resources'])
        report = json.loads((compiler.PACK/'delivery-report-v1.json').read_text())
        self.assertEqual(report['sourceSha256'], hashlib.sha256((compiler.PACK/'source-v1.json').read_bytes()).hexdigest())

    def test_graph_is_acyclic_and_links_are_consistent(self):
        nodes = {s['id']: s for s in self.source['skills']}
        done = set()
        while len(done) < len(nodes):
            ready = {i for i,s in nodes.items() if i not in done and set(s['prerequisites']) <= done}
            self.assertTrue(ready, 'Dangling dependency or cycle')
            done.update(ready)
        for skill in nodes.values():
            for child in skill['children']:
                self.assertIn(skill['id'], nodes[child]['prerequisites'])
            for resource in skill['learning_resources']:
                self.assertTrue(resource['url'].startswith('https://'))

    def test_supported_routes_cannot_acquire_answer_keys(self):
        self.assertFalse(self.bank['releaseEnabled'])
        self.assertEqual(self.bank['reviewStatus'], 'pending')
        for skill in self.bank['skills']:
            for exercise in skill['exercises']:
                for item in exercise['items']:
                    if exercise['assessmentMode'] == 'human_review':
                        self.assertIsNone(item['answer'])
                        self.assertEqual(item['interaction']['kind'], 'workshop')
                        self.assertTrue(exercise['limitations'])
                    for media in item['stimuli']:
                        if media['kind'] == 'diagram':
                            path = compiler.ASSETS/(media['assetId']+'.svg')
                            self.assertEqual(hashlib.sha256(path.read_bytes()).hexdigest(),media['assetId'])

    def test_svg_and_unknown_media_fail_closed(self):
        for svg in ['<svg><script>alert(1)</script></svg>', '<svg onload="run()"/>', '<svg><image href="https://example.com"/></svg>', '<svg><rect fill="url(https://example.com)"/></svg>']:
            with self.assertRaises(compiler.Unsupported): compiler.asset(svg)
        with self.assertRaises(compiler.Unsupported): compiler.visual({'kind':'unknown'})
        source_item = self.source['skills'][0]['practice_items'][0]
        with self.assertRaises(compiler.Unsupported):
            compiler.convert(self.source['skills'][0], {**source_item,'stimulus':{'audio':{'script':'private answer'}}})

    def test_clock_coordinates_ignore_platform_trig_roundoff(self):
        def clocks(value):
            if isinstance(value, dict):
                if value.get('kind') == 'analogue_clock':
                    yield value
                for child in value.values():
                    yield from clocks(child)
            elif isinstance(value, list):
                for child in value:
                    yield from clocks(child)

        visuals = list(clocks(self.source))
        self.assertTrue(visuals)
        sine, cosine = math.sin, math.cos
        # Simulate the last-bit differences observed between host libm builds.
        # The complete generated SVG (and therefore its hash) must remain equal.
        with patch.object(compiler, 'asset', side_effect=lambda svg: svg):
            expected = [compiler.visual(v) for v in visuals]
            for direction in (math.inf, -math.inf):
                with patch.object(math, 'sin', side_effect=lambda a: math.nextafter(sine(a), direction)), \
                     patch.object(math, 'cos', side_effect=lambda a: math.nextafter(cosine(a), direction)):
                    self.assertEqual([compiler.visual(v) for v in visuals], expected)
        self.assertEqual(compiler.clock_coordinate(-0.0), '0')
        self.assertEqual(compiler.clock_coordinate(-0.000000001), '0')
        self.assertEqual(compiler.clock_coordinate(50.00000000000001), '50')
        self.assertEqual(compiler.clock_coordinate(12.3456789), '12.345679')

    def test_hints_and_worked_examples_are_specific_and_non_leaking(self):
        old_boilerplate = {
            'Read the question again. What information do you have?',
            'Try a smaller example or explore the idea with a grown-up.',
        }
        for skill in self.bank['skills']:
            for exercise in skill['exercises']:
                for item in exercise['items']:
                    self.assertGreaterEqual(len(item['hints']), 2)
                    for hint in item['hints']:
                        self.assertNotIn(hint, old_boilerplate)
                        self.assertNotIn('Keep in mind:', hint)
                        self.assertTrue(1 <= len(hint) <= 500)
                    self.assertIn('question', item['hints'][0].lower())
                    we = item.get('workedExample', '')
                    self.assertTrue(1 <= len(we) <= 500, exercise['id'])
                    self.assertNotEqual(we, item['explanation'], exercise['id'])
                    self.assertNotIn('Similar example:', we, exercise['id'])
                    self.assertNotIn('Keep in mind:', we, exercise['id'])
                    self.assertNotIn('1 dots', item['explanation'])
                    self.assertNotIn('1 groups', item['explanation'])

    def test_workshop_fallbacks_preserve_safe_stimuli_without_leaking_audio_scripts(self):
        by_skill = {s['skillId']: {e['id']: e for e in s['exercises']} for s in self.bank['skills']}
        # Unreviewed audio-only listening workshop gets grown-up guidance without leaking hidden script.
        pa_skill = next(s for s in self.source['skills'] if s['id'] == 'E-K-PA-001')
        pa_ws = compiler.workshop_stimuli(pa_skill['practice_items'][0]['stimulus'], 'Media/control needed: audio')
        self.assertTrue(pa_ws)
        self.assertNotIn('Birds fly.', json.dumps(pa_ws))
        # Situational context_note on E-K-OLC-006 gesture workshops is preserved on workshop fallback.
        olc_skill = next(s for s in self.source['skills'] if s['id'] == 'E-K-OLC-006')
        olc_ws = compiler.workshop_stimuli(olc_skill['practice_items'][0]['stimulus'], 'Media/control needed: audio')
        self.assertIn('sleeping baby', json.dumps(olc_ws).lower())
        # Live E-K-OLC-006.P01 compiles to graded audio + diagram without leaking hidden transcript.
        olc_live = by_skill['E-K-OLC-006']['E-K-OLC-006.P01']['items'][0]
        self.assertTrue(any(st.get('kind') == 'audio' for st in olc_live['stimuli']))
        self.assertNotIn('sleeping baby', json.dumps(olc_live['stimuli']).lower())
        # Verify no hidden audio script (len >= 8) leaks into any non-context_note workshop stimulus.
        src_items = {it['id']: it for s in self.source['skills'] for it in s['practice_items']}
        for skill in self.bank['skills']:
            for ex in skill['exercises']:
                if ex['assessmentMode'] != 'human_review':
                    continue
                src_stim = src_items[ex['id']].get('stimulus', {})
                ctx = (src_stim.get('context_note') or '').strip().lower()
                hidden = compiler._hidden_audio_scripts(src_stim)
                visible = ' '.join(
                    st.get('text', '')
                    for st in ex['items'][0]['stimuli']
                    if st.get('text', '').strip().lower() != ctx
                ).lower()
                for sc in hidden:
                    if len(sc) >= 8:
                        self.assertNotIn(sc, visible, ex['id'])
        # Option-audio workshop preserves the written target word.
        ph_item = by_skill['E-K-PH-002']['E-K-PH-002.P01']['items'][0]
        self.assertTrue(any(st.get('kind') == 'passage' and st.get('text') == 'bag' for st in ph_item['stimuli']))
        # Queue 5-option workshop preserves the rendered queue diagram.
        q_item = by_skill['M-K-013']['M-K-013.P01']['items'][0]
        self.assertTrue(any(st.get('kind') == 'diagram' for st in q_item['stimuli']))
        # Materials workshop preserves materials list.
        mat_item = by_skill['M-4-090']['M-4-090.P01']['items'][0]
        self.assertTrue(any('Squared paper' in st.get('text', '') for st in mat_item['stimuli']))
        # Interactive number-line placement items stay workshops with their diagram preserved.
        for sid, eid in [('M-K-031', 'M-K-031.P02'), ('M-3-029', 'M-3-029.P01')]:
            nl_ex = by_skill[sid][eid]
            self.assertEqual(nl_ex['assessmentMode'], 'human_review', eid)
            self.assertTrue(any(st.get('kind') == 'diagram' for st in nl_ex['items'][0]['stimuli']), eid)

    def test_new_svg_renderers_unblock_maths_items(self):
        report = json.loads((compiler.PACK/'delivery-report-v1.json').read_text())
        self.assertGreaterEqual(report['automaticItems'], 6700)
        by_skill = {s['skillId']: {e['id']: e for e in s['exercises']} for s in self.bank['skills']}
        for sid, eid in [
            ('M-K-014', 'M-K-014.P01'),
            ('M-K-027', 'M-K-027.P01'),
            ('M-K-029', 'M-K-029.P01'),
            ('M-K-037', 'M-K-037.P01'),
            ('M-K-047', 'M-K-047.P01'),
            ('M-1-006', 'M-1-006.P01'),
            ('M-2-033', 'M-2-033.P01'),
            ('M-4-027', 'M-4-027.P01'),
            ('M-6-034', 'M-6-034.P01'),
            ('E-4-RC-002', 'E-4-RC-002.P01'),
        ]:
            ex = by_skill[sid][eid]
            self.assertEqual(ex['assessmentMode'], 'automatic', eid)
            self.assertTrue(ex['items'][0]['stimuli'], eid)
        # Subtraction object_set options with crossed_out_ids render distinct diagrams with crosses.
        sub_opts = by_skill['M-K-021']['M-K-021.P02']['items'][0]['interaction']['options']
        opt_assets = {o['id']: o['diagram'] for o in sub_opts}
        self.assertNotEqual(opt_assets['a'], opt_assets['b'])
        self.assertIn('<line ', (compiler.ASSETS / (opt_assets['a'] + '.svg')).read_text())
        # Full-turn 360° angle draws a circle arc; rotated baseline uses a polyline right-angle marker.
        full_svg = (compiler.ASSETS / (by_skill['M-4-030']['M-4-030.P10']['items'][0]['stimuli'][0]['assetId'] + '.svg')).read_text()
        self.assertIn('<circle cx="50" cy="86" r="20"', full_svg)
        rot_svg = (compiler.ASSETS / (by_skill['M-4-030']['M-4-030.P03']['items'][0]['stimuli'][0]['assetId'] + '.svg')).read_text()
        self.assertIn('<polyline ', rot_svg)
        self.assertNotIn('<rect ', rot_svg)

    def test_audio_allowlist_fail_closed_and_reviewed_compilation(self):
        # Unreviewed audio fails closed; reviewed allowlisted audio compiles to kind=audio without leaking script.
        olc_skill = next(s for s in self.source['skills'] if s['id'] == 'E-K-OLC-001')
        olc_item = olc_skill['practice_items'][0]
        asset_id = compiler.audio_asset_id(olc_item['stimulus']['audio'])
        self.assertRegex(asset_id, r'^ww-audio-nsw-[a-f0-9]{16}$')
        with self.assertRaises(compiler.Unsupported):
            compiler.convert(olc_skill, olc_item, approved_audio=set())
        interaction, stimuli, answer = compiler.convert(olc_skill, olc_item, approved_audio={asset_id})
        self.assertEqual(interaction['kind'], 'single_choice')
        self.assertIsNotNone(answer)
        self.assertIn({'kind': 'audio', 'assetId': asset_id}, stimuli)
        self.assertNotIn(olc_item['stimulus']['audio']['script'], json.dumps(stimuli))
        # Graded E-K-OLC-006 with approved audio suppresses context_note duplicating hidden transcript.
        gest_skill = next(s for s in self.source['skills'] if s['id'] == 'E-K-OLC-006')
        gest_item = gest_skill['practice_items'][0]
        gest_aid = compiler.audio_asset_id(gest_item['stimulus']['audio'])
        _, gest_stimuli, _ = compiler.convert(gest_skill, gest_item, approved_audio={gest_aid})
        self.assertIn({'kind': 'audio', 'assetId': gest_aid}, gest_stimuli)
        self.assertNotIn('sleeping baby', json.dumps(gest_stimuli).lower())

        # Audio recording plan tracks all blocked audio items honestly with pending review status.
        plan = json.loads((compiler.PACK / 'audio-recording-plan-v1.json').read_text())
        self.assertEqual(plan['reviewStatus'], 'pending')
        self.assertFalse(plan['releaseEnabled'])
        self.assertEqual(plan['reviewedRecordings'], len(compiler.approved_audio_assets()))
        self.assertGreaterEqual(plan['reviewedRecordings'], 326)
        self.assertGreaterEqual(plan['totalAudioItems'], 1070)
        self.assertGreaterEqual(plan['uniqueRecordings'], 1100)
        self.assertTrue(all(compiler.AUDIO_ID_RE.match(r['assetId']) for r in plan['recordings']))
        tiers = [r['priorityTier'] for r in plan['recordings']]
        self.assertEqual(tiers, sorted(tiers))
        # Contrasting tone variants in E-3-OLC-003 keep distinct assetIds and delivery notes.
        tone_recs = [r for r in plan['recordings'] if 'E-3-OLC-003' in r['skills']]
        self.assertEqual(len(tone_recs), 15)
        self.assertTrue(all(r['productionNote'] for r in tone_recs))


if __name__ == '__main__': unittest.main()
