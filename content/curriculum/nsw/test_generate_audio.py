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

            # Filtered --review-status reviewed only approves selected_ids, not other files on disk.
            rec2 = self.plan['recordings'][1]
            mp3_path2 = tmp_root / rec2['suggestedPath'].lstrip('/')
            mp3_path2.write_bytes(b'ID3' + b'\x01' * 512)
            manifest2 = gen.update_manifest(
                manifest_path,
                self.plan,
                gen.DEFAULT_VOICE_ID,
                gen.DEFAULT_MODEL_ID,
                review_status='reviewed',
                public_dir=tmp_root,
                selected_ids={rec['assetId']},
            )
            statuses = {a['id']: a['reviewStatus'] for a in manifest2['assets']}
            self.assertEqual(statuses[rec['assetId']], 'reviewed')
            self.assertEqual(statuses[rec2['assetId']], 'pending')

            # Non-MP3 --output-format is rejected; out-of-checkout --manifest path works.
            with self.assertRaises(SystemExit):
                gen.main(['--output-format', 'pcm_44100', '--dry-run'])
            before_dry = manifest_path.read_text()
            self.assertEqual(gen.main(['--manifest', str(manifest_path), '--sync-manifest-only', '--review-status', 'reviewed', '--dry-run']), 0)
            self.assertEqual(manifest_path.read_text(), before_dry)
            self.assertEqual(gen.main(['--manifest', str(manifest_path), '--sync-manifest-only']), 0)

    def test_delay_arg_defaults_and_parses(self):
        self.assertEqual(gen.parse_args([]).delay, 0.0)
        self.assertEqual(gen.parse_args(['--workers', '1', '--delay', '1.5']).delay, 1.5)


if __name__ == '__main__':
    unittest.main()
