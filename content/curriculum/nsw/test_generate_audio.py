import importlib.util
import json
import pathlib
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[3]
spec = importlib.util.spec_from_file_location('generate_nsw_audio', ROOT / 'scripts/generate-nsw-audio.py')
gen = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gen)


class AudioGeneratorTests(unittest.TestCase):
    def setUp(self):
        self.plan = json.loads((ROOT / 'content/curriculum/nsw/audio-recording-plan-v1.json').read_text())

    def test_default_voice_and_filtering(self):
        self.assertEqual(gen.DEFAULT_VOICE_ID, 'XrExE9yKIg1WjnnlVkGX')
        tier1 = gen.select_recordings(self.plan, tiers=[1])
        self.assertTrue(tier1)
        self.assertTrue(all(r['priorityTier'] == 1 for r in tier1))
        stim = gen.select_recordings(self.plan, kind='stimulus', limit=5)
        self.assertEqual(len(stim), 5)
        self.assertTrue(all('stimulus' in r['kind'] for r in stim))

    def test_voice_settings_adapt_for_tone_notes(self):
        mocking = gen.voice_settings_for({'productionNote': 'mocking and insincere'})
        warm = gen.voice_settings_for({'productionNote': 'warm and sincere'})
        self.assertLess(mocking['stability'], warm['stability'])
        self.assertGreater(mocking['style'], warm['style'])

    def test_update_manifest_never_leaks_scripts_and_keeps_review_gate_honest(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp_root = pathlib.Path(tmp)
            manifest_path = tmp_root / 'audio-v1.json'
            rec = self.plan['recordings'][0]
            mp3_path = tmp_root / rec['suggestedPath'].lstrip('/')
            mp3_path.parent.mkdir(parents=True, exist_ok=True)
            mp3_path.write_bytes(b'ID3' + b'\x00' * 512)

            manifest = gen.update_manifest(
                manifest_path,
                self.plan,
                gen.DEFAULT_VOICE_ID,
                gen.DEFAULT_MODEL_ID,
                review_status='pending',
                public_dir=tmp_root,
            )
            self.assertEqual(manifest['reviewStatus'], 'pending')
            self.assertEqual(len(manifest['assets']), 1)
            asset = manifest['assets'][0]
            self.assertEqual(asset['id'], rec['assetId'])
            self.assertEqual(asset['reviewStatus'], 'pending')
            self.assertNotIn('script', asset)
            self.assertNotIn(rec['script'], manifest_path.read_text())


if __name__ == '__main__':
    unittest.main()
