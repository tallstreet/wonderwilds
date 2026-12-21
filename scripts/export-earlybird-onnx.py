#!/usr/bin/env python3
"""Export sahilmahendrakar/Earlybird-29M (MIT) to browser-ready INT8 ONNX models.

Usage:
    python3 scripts/export-earlybird-onnx.py \\
        --out-dir frontend/public/assets/models/earlybird

Requirements (in a separate Python 3.12+ venv):
    pip install "torch>=2.5" "transformers>=5" safetensors huggingface_hub \\
        onnx onnxruntime onnxscript numpy
"""

from __future__ import annotations

import argparse
import hashlib
import json
import tempfile
from pathlib import Path

import numpy as np
import onnx
import onnxruntime as ort
import torch
import torch.nn as nn
import torch.nn.functional as F
from huggingface_hub import snapshot_download
from onnxruntime.quantization import QuantType, quantize_dynamic
from safetensors import safe_open
from safetensors.torch import load_file
from transformers import AutoConfig, AutoTokenizer, MoonshineStreamingForConditionalGeneration

DEFAULT_MODEL_ID = "sahilmahendrakar/Earlybird-29M"
DEFAULT_REVISION = "b24d6bd6b92ab2a0ef31e438b775662d495c0860"
MODEL_DATA_FILES = [
    "config.json",
    "generation_config.json",
    "tokenizer.json",
    "tokenizer_config.json",
    "earlybird.safetensors",
]
DEFAULT_OUT_DIR = Path("frontend/public/assets/models/earlybird")
SAMPLE_RATE = 16000
MAX_DECODER_LEN = 128


class EarlybirdEncoderOnnx(nn.Module):
    """Whole-utterance Earlybird encoder fused with decoder position projection."""

    def __init__(self, enc: nn.Module, dec: nn.Module, cfg: object) -> None:
        super().__init__()
        self.enc = enc
        self.dec_pos_emb = dec.pos_emb
        self.dec_proj = dec.proj
        self.num_heads = int(cfg.num_attention_heads)
        self.head_dim = int(cfg.head_dim)
        self.hidden_size = int(cfg.hidden_size)
        self.back = [int(w[0]) for w in cfg.encoder_config.sliding_windows]
        self.ahead = [max(0, int(w[1]) - 1) for w in cfg.encoder_config.sliding_windows]
        self.frame_len = int(enc.embedder.frame_len)

    def forward(self, input_values: torch.Tensor) -> torch.Tensor:
        n_frames = input_values.shape[1] // self.frame_len
        x = input_values[:, : n_frames * self.frame_len].reshape(1, -1, self.frame_len)
        e = self.enc.embedder
        # Exact mathematical equivalent of torch.asinh(exp(log_k) * cmvn(x))
        # using standard ONNX ops for universal onnxruntime-web compatibility.
        u = torch.exp(e.comp.log_k) * e.cmvn(x)
        comp = torch.sign(u) * torch.log(torch.abs(u) + torch.sqrt(u * u + 1.0))
        h = F.silu(e.linear(comp)).transpose(1, 2)

        k1, s1 = int(e.conv1.kernel_size[0]), int(e.conv1.stride[0])
        h = F.pad(h, (k1 - 1, k1 - 1))
        y = F.silu(F.conv1d(h, e.conv1.weight, e.conv1.bias, stride=s1))

        k2, s2 = int(e.conv2.kernel_size[0]), int(e.conv2.stride[0])
        y = F.pad(y, (k2 - 1, k2 - 1))
        z = F.conv1d(y, e.conv2.weight, e.conv2.bias, stride=s2).transpose(1, 2)

        t_len = z.shape[1]
        idx = torch.arange(t_len, device=z.device)
        dist = idx[:, None] - idx[None, :]
        hidden = z
        scale = self.head_dim**-0.5

        for layer_idx, layer in enumerate(self.enc.layers):
            a = layer.self_attn
            ln = layer.input_layernorm(hidden)
            q = a.q_proj(ln).reshape(1, t_len, self.num_heads, self.head_dim).transpose(1, 2)
            k = a.k_proj(ln).reshape(1, t_len, self.num_heads, self.head_dim).transpose(1, 2)
            v = a.v_proj(ln).reshape(1, t_len, self.num_heads, self.head_dim).transpose(1, 2)
            mask = ((dist >= 0) & (dist < self.back[layer_idx])) | (
                (dist < 0) & (-dist <= self.ahead[layer_idx])
            )
            scores = torch.matmul(q, k.transpose(-2, -1)) * scale
            scores = torch.where(
                mask.unsqueeze(0).unsqueeze(0), scores, torch.full_like(scores, -1e9)
            )
            attn = torch.softmax(scores, dim=-1)
            out = torch.matmul(attn, v).transpose(1, 2).reshape(1, t_len, self.hidden_size)
            hidden = hidden + a.o_proj(out)
            hidden = hidden + layer.mlp(layer.post_attention_layernorm(hidden))

        hidden = self.enc.final_norm(hidden)
        pos = self.dec_pos_emb(idx)
        return self.dec_proj(hidden + pos)


class EarlybirdDecoderOnnx(nn.Module):
    """Autoregressive Earlybird decoder with precomputed RoPE tables."""

    def __init__(self, dec: nn.Module, proj_out: nn.Module, cfg: object) -> None:
        super().__init__()
        self.dec = dec
        self.proj_out = proj_out
        self.num_heads = int(cfg.num_attention_heads)
        self.head_dim = int(cfg.head_dim)
        self.hidden_size = int(cfg.hidden_size)
        self.rot_dim = int(self.head_dim * float(cfg.rope_parameters["partial_rotary_factor"]))

        pos = torch.arange(MAX_DECODER_LEN, dtype=torch.float32)
        fr = pos[:, None] * dec.rotary_emb.inv_freq[None, :].float()
        self.register_buffer("cos_table", fr.cos().repeat_interleave(2, dim=-1))
        self.register_buffer("sin_table", fr.sin().repeat_interleave(2, dim=-1))

    def _rope(self, x: torch.Tensor, cos: torch.Tensor, sin: torch.Tensor) -> torch.Tensor:
        xr = x[:, :, :, : self.rot_dim]
        xp = x[:, :, :, self.rot_dim :]
        x_even = xr[:, :, :, 0::2]
        x_odd = xr[:, :, :, 1::2]
        rot = torch.stack((-x_odd, x_even), dim=-1).reshape(1, self.num_heads, -1, self.rot_dim)
        return torch.cat([xr * cos + rot * sin, xp], dim=-1)

    def forward(
        self, input_ids: torch.Tensor, encoder_hidden_states: torch.Tensor
    ) -> torch.Tensor:
        seq_len = input_ids.shape[1]
        enc_len = encoder_hidden_states.shape[1]
        x = self.dec.embed_tokens(input_ids)
        pos = torch.arange(seq_len, device=input_ids.device)
        causal = pos[:, None] >= pos[None, :]
        cos = self.cos_table[:seq_len].unsqueeze(0).unsqueeze(0)
        sin = self.sin_table[:seq_len].unsqueeze(0).unsqueeze(0)
        scale = self.head_dim**-0.5

        for layer in self.dec.layers:
            a = layer.self_attn
            h = layer.input_layernorm(x)
            q = self._rope(
                a.q_proj(h).reshape(1, seq_len, self.num_heads, self.head_dim).transpose(1, 2),
                cos,
                sin,
            )
            k = self._rope(
                a.k_proj(h).reshape(1, seq_len, self.num_heads, self.head_dim).transpose(1, 2),
                cos,
                sin,
            )
            v = a.v_proj(h).reshape(1, seq_len, self.num_heads, self.head_dim).transpose(1, 2)
            scores = torch.matmul(q, k.transpose(-2, -1)) * scale
            scores = torch.where(
                causal.unsqueeze(0).unsqueeze(0), scores, torch.full_like(scores, -1e9)
            )
            attn = torch.softmax(scores, dim=-1)
            out = torch.matmul(attn, v).transpose(1, 2).reshape(1, seq_len, self.hidden_size)
            x = x + a.o_proj(out)

            c = layer.encoder_attn
            h2 = layer.post_attention_layernorm(x)
            cq = c.q_proj(h2).reshape(1, seq_len, self.num_heads, self.head_dim).transpose(1, 2)
            ck = (
                c.k_proj(encoder_hidden_states)
                .reshape(1, enc_len, self.num_heads, self.head_dim)
                .transpose(1, 2)
            )
            cv = (
                c.v_proj(encoder_hidden_states)
                .reshape(1, enc_len, self.num_heads, self.head_dim)
                .transpose(1, 2)
            )
            cscores = torch.matmul(cq, ck.transpose(-2, -1)) * scale
            cattn = torch.softmax(cscores, dim=-1)
            cout = torch.matmul(cattn, cv).transpose(1, 2).reshape(1, seq_len, self.hidden_size)
            x = x + c.o_proj(cout)
            x = x + layer.mlp(layer.final_layernorm(x))

        return self.proj_out(self.dec.norm(x))


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def unpack_earlybird_safetensors(path: Path) -> dict[str, torch.Tensor]:
    """Unpack Earlybird's 4-bit group-quantized safetensors into a float state dict."""
    with safe_open(str(path), framework="pt") as f:
        metadata = f.metadata() or {}
        meta = json.loads(metadata["earlybird"])
    tensors = load_file(str(path))
    state_dict: dict[str, torch.Tensor] = {}
    for name, info in meta.items():
        if info["bits"] == 16:
            state_dict[name] = tensors[name].float()
            continue
        q = tensors[name + ".q"]
        if info["bits"] == 4:
            codes = torch.empty(q.numel() * 2, dtype=torch.uint8)
            codes[0::2] = q & 15
            codes[1::2] = q >> 4
            codes = codes[: info["codes"]]
        else:
            codes = q
        scale = tensors[name + ".s"].float()
        zero = tensors[name + ".z"].float()
        cols = codes.reshape(scale.shape[0], info["n"]).float()
        pad = scale.shape[1] * info["group"] - info["n"]
        if pad:
            cols = torch.cat([cols, cols[:, -1:].expand(-1, pad)], dim=1)
        grouped = cols.reshape(scale.shape[0], scale.shape[1], info["group"]) * scale[..., None] + zero[..., None]
        state_dict[name] = grouped.reshape(scale.shape[0], -1)[:, : info["n"]].reshape(info["shape"])
    return state_dict


def export_models(model_id: str, revision: str, out_dir: Path) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    local_dir = Path(
        snapshot_download(
            model_id,
            revision=revision,
            allow_patterns=MODEL_DATA_FILES,
        )
    )

    cfg = AutoConfig.from_pretrained(str(local_dir), local_files_only=True)
    model = MoonshineStreamingForConditionalGeneration(cfg).eval()
    state_dict = unpack_earlybird_safetensors(local_dir / "earlybird.safetensors")
    missing, unexpected = model.load_state_dict(state_dict, strict=False)
    model.tie_weights()
    bad_missing = [k for k in missing if not k.endswith("proj_out.weight")]
    if bad_missing or unexpected:
        raise RuntimeError(f"Unexpected Earlybird weights mismatch: missing={bad_missing}, unexpected={unexpected}")
    tokenizer = AutoTokenizer.from_pretrained(str(local_dir), local_files_only=True)

    enc_mod = EarlybirdEncoderOnnx(model.model.encoder, model.model.decoder, cfg).eval()
    dec_mod = EarlybirdDecoderOnnx(model.model.decoder, model.proj_out, cfg).eval()

    dummy_audio = torch.randn(1, SAMPLE_RATE, dtype=torch.float32) * 0.01
    with torch.no_grad():
        dummy_enc = enc_mod(dummy_audio)

    with tempfile.TemporaryDirectory(prefix="earlybird-export-") as tmp:
        tmp_path = Path(tmp)
        enc_fp32 = tmp_path / "encoder_fp32.onnx"
        dec_fp32 = tmp_path / "decoder_fp32.onnx"

        torch.onnx.export(
            enc_mod,
            (dummy_audio,),
            str(enc_fp32),
            input_names=["input_values"],
            output_names=["encoder_hidden_states"],
            dynamic_shapes={
                "input_values": {1: torch.export.Dim("audio_len", min=1280, max=160000)}
            },
            opset_version=18,
            dynamo=True,
        )
        torch.onnx.export(
            dec_mod,
            (torch.tensor([[1, 50]], dtype=torch.int64), dummy_enc),
            str(dec_fp32),
            input_names=["input_ids", "encoder_hidden_states"],
            output_names=["logits"],
            dynamic_shapes={
                "input_ids": {1: torch.export.Dim("dec_len", min=1, max=MAX_DECODER_LEN)},
                "encoder_hidden_states": {1: torch.export.Dim("enc_len", min=1, max=500)},
            },
            opset_version=18,
            dynamo=True,
        )

        for name, fp32_path in [("encoder", enc_fp32), ("decoder", dec_fp32)]:
            single_path = tmp_path / f"{name}_single.onnx"
            quant_path = out_dir / f"{name}.onnx"
            proto = onnx.load(str(fp32_path), load_external_data=True)
            onnx.save_model(proto, str(single_path), save_as_external_data=False)
            quantize_dynamic(str(single_path), str(quant_path), weight_type=QuantType.QUInt8)

    vocab = [tokenizer.convert_ids_to_tokens(i) for i in range(len(tokenizer))]
    vocab_path = out_dir / "vocab.json"
    vocab_path.write_text(json.dumps(vocab, ensure_ascii=False), encoding="utf-8")

    # Smoke-test exported sessions across dynamic audio & token lengths
    sess_enc = ort.InferenceSession(
        str(out_dir / "encoder.onnx"), providers=["CPUExecutionProvider"]
    )
    sess_dec = ort.InferenceSession(
        str(out_dir / "decoder.onnx"), providers=["CPUExecutionProvider"]
    )
    for n_samples in (8000, 16000):
        wav = np.zeros((1, n_samples), dtype=np.float32)
        enc_out = sess_enc.run(None, {"input_values": wav})[0]
        logits = sess_dec.run(
            None,
            {
                "input_ids": np.array([[int(cfg.decoder_start_token_id)]], dtype=np.int64),
                "encoder_hidden_states": enc_out,
            },
        )[0]
        assert logits.shape == (1, 1, len(vocab)), f"Unexpected logits shape: {logits.shape}"

    manifest = {
        "schemaVersion": 1,
        "modelId": model_id,
        "license": "MIT",
        "sampleRate": SAMPLE_RATE,
        "bosTokenId": int(cfg.decoder_start_token_id),
        "eosTokenId": int(cfg.eos_token_id),
        "padTokenId": int(cfg.pad_token_id),
        "vocabSize": len(vocab),
        "files": {
            "encoder": {
                "path": "encoder.onnx",
                "bytes": (out_dir / "encoder.onnx").stat().st_size,
                "sha256": sha256_file(out_dir / "encoder.onnx"),
            },
            "decoder": {
                "path": "decoder.onnx",
                "bytes": (out_dir / "decoder.onnx").stat().st_size,
                "sha256": sha256_file(out_dir / "decoder.onnx"),
            },
            "vocab": {
                "path": "vocab.json",
                "bytes": vocab_path.stat().st_size,
                "sha256": sha256_file(vocab_path),
            },
        },
    }
    manifest_path = out_dir / "manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(f"Exported Earlybird ONNX assets to {out_dir}")
    for key, meta in manifest["files"].items():
        print(f"  {key}: {meta['path']} ({meta['bytes'] / 1e6:.2f} MB)")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--model-id", default=DEFAULT_MODEL_ID)
    parser.add_argument("--revision", default=DEFAULT_REVISION)
    parser.add_argument("--out-dir", type=Path, default=DEFAULT_OUT_DIR)
    args = parser.parse_args()
    export_models(args.model_id, args.revision, args.out_dir)


if __name__ == "__main__":
    main()
