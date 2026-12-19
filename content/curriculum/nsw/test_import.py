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
                        self.assertTrue(1 <= len(hint) <= 500)
                    we = item.get('workedExample', '')
                    self.assertTrue(1 <= len(we) <= 500, exercise['id'])
                    self.assertNotEqual(we, item['explanation'], exercise['id'])
                    self.assertNotIn('1 dots', item['explanation'])
                    self.assertNotIn('1 groups', item['explanation'])

    def test_workshop_fallbacks_preserve_safe_stimuli_without_leaking_audio_scripts(self):
        by_skill = {s['skillId']: {e['id']: e for e in s['exercises']} for s in self.bank['skills']}
        # Audio-only listening workshop gets grown-up guidance without leaking hidden script.
        pa_item = by_skill['E-K-PA-001']['E-K-PA-001.P01']['items'][0]
        self.assertTrue(pa_item['stimuli'])
        self.assertNotIn('Birds fly.', json.dumps(pa_item['stimuli']))
        # Option-audio workshop preserves the written target word.
        ph_item = by_skill['E-K-PH-002']['E-K-PH-002.P01']['items'][0]
        self.assertTrue(any(st.get('kind') == 'passage' and st.get('text') == 'bag' for st in ph_item['stimuli']))
        # Queue 5-option workshop preserves the rendered queue diagram.
        q_item = by_skill['M-K-013']['M-K-013.P01']['items'][0]
        self.assertTrue(any(st.get('kind') == 'diagram' for st in q_item['stimuli']))
        # Materials workshop preserves materials list.
        mat_item = by_skill['M-4-090']['M-4-090.P01']['items'][0]
        self.assertTrue(any('Squared paper' in st.get('text', '') for st in mat_item['stimuli']))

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


if __name__ == '__main__': unittest.main()
