#!/usr/bin/env python3
"""Generates a growing fake world-models batch for testing and perfcheck (stdlib only)."""
import argparse
import json
import os
import struct
import sys
import time
from pathlib import Path

# Minimal valid 2x2 looping GIF89a (64+ bytes)
SAMPLE_GIF = (
    b"GIF89a\x02\x00\x02\x00\x80\x00\x00\xff\x00\x00\x00\xff\x00"
    b"!\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00"
    b",\x00\x00\x00\x00\x02\x00\x02\x00\x00\x02\x02\x44\x01\x00;"
)

# Pure-Python CRC32C (Castagnoli) table
_CRC32C_POLY = 0x82F63B78
_CRC32C_TABLE = []
for _i in range(256):
    _c = _i
    for _ in range(8):
        _c = (_c >> 1) ^ _CRC32C_POLY if (_c & 1) else (_c >> 1)
    _CRC32C_TABLE.append(_c)


def crc32c(data: bytes) -> int:
    crc = 0xFFFFFFFF
    for b in data:
        crc = _CRC32C_TABLE[(crc ^ b) & 0xFF] ^ (crc >> 8)
    return crc ^ 0xFFFFFFFF


def mask_crc(c: int) -> int:
    return (((c >> 15) | ((c << 17) & 0xFFFFFFFF)) + 0xA282EAD8) & 0xFFFFFFFF


def encode_varint(v: int) -> bytes:
    out = bytearray()
    while True:
        b = v & 0x7F
        v >>= 7
        if v:
            out.append(b | 0x80)
        else:
            out.append(b)
            return bytes(out)


def pack_tfrecord(payload: bytes) -> bytes:
    lb = struct.pack("<Q", len(payload))
    lcrc = struct.pack("<I", mask_crc(crc32c(lb)))
    dcrc = struct.pack("<I", mask_crc(crc32c(payload)))
    return lb + lcrc + payload + dcrc


def make_scalar_event(wall_time: float, step: int, tag: str, value: float) -> bytes:
    tb = tag.encode("utf-8")
    val = b"\x0a" + encode_varint(len(tb)) + tb + b"\x15" + struct.pack("<f", value)
    summary = b"\x0a" + encode_varint(len(val)) + val
    ev = b"\x09" + struct.pack("<d", wall_time)
    if step != 0:
        ev += b"\x10" + encode_varint(step)
    ev += b"\x2a" + encode_varint(len(summary)) + summary
    return ev


def make_gif_event(wall_time: float, step: int, tag: str, w: int, h: int, gif: bytes) -> bytes:
    img = (
        b"\x08" + encode_varint(h)
        + b"\x10" + encode_varint(w)
        + b"\x18\x03"
        + b"\x22" + encode_varint(len(gif)) + gif
    )
    tb = tag.encode("utf-8")
    val = b"\x0a" + encode_varint(len(tb)) + tb + b"\x22" + encode_varint(len(img)) + img
    summary = b"\x0a" + encode_varint(len(val)) + val
    ev = b"\x09" + struct.pack("<d", wall_time)
    if step != 0:
        ev += b"\x10" + encode_varint(step)
    ev += b"\x2a" + encode_varint(len(summary)) + summary
    return ev


def setup_batch(root: Path, runs: list[tuple[str, str, int]], clip_bytes_size: int) -> Path:
    batch = root / "jobs" / "fake_bench" / "out" / "batch-deadbee"
    for sub in ("logdir", "logs", "done", "claimed", "locks", "results"):
        (batch / sub).mkdir(parents=True, exist_ok=True)
    (batch / "SLOTS").write_text("3\n")
    (batch / "BATCH_SHA").write_text("deadbeef00000000000000000000000000000000\n")
    (batch / "CODE_SHA").write_text("deadbeef00000000000000000000000000000000\n")
    (batch / "queue.txt").write_text(
        "\n".join(f"{name} {var} {seed}" for name, var, seed in runs) + "\n"
    )
    now_iso = time.strftime("%Y-%m-%dT%H:%M:%S-06:00")
    (batch / "queue.log").write_text(f"[queue] {now_iso} start (fake_run.py)\n")

    for name, var, seed in runs:
        ld = batch / "logdir" / name
        hydra = ld / ".hydra"
        hydra.mkdir(parents=True, exist_ok=True)
        (hydra / "config.yaml").write_text(
            f"seed: {seed}\n"
            f"env:\n  task: atari_pong\n  steps: 410000.0\n"
            f"run:\n  issue: GH-999\n  purpose: bench\n  variant: {var}\n"
        )
        (hydra / "overrides.yaml").write_text(
            f"- env.task=atari_pong\n- seed={seed}\n- +run.variant={var}\n"
        )
        (batch / "logs" / f"{name}.log").write_text(
            f"[job] {now_iso} attempt 1 code=deadbeef00000000000000000000000000000000 "
            f"name={name} variant={var} seed={seed} (from frame 0)\n"
        )
        (ld / "console.log").write_text(f"Starting {name}\n")
        # Create initial metrics + event file with a padded GIF of requested size
        ev_file = ld / f"events.out.tfevents.{int(time.time())}.fake.{os.getpid()}.0"
        big_gif = SAMPLE_GIF
        if clip_bytes_size > len(SAMPLE_GIF):
            # Insert a valid GIF comment extension block before trailer (0x3b) to hit exact target size
            pad_need = clip_bytes_size - len(SAMPLE_GIF)
            chunks = bytearray()
            chunks += b"\x21\xfe"
            rem = pad_need
            while rem > 0:
                sz = min(255, rem)
                chunks.append(sz)
                chunks += b"\x00" * sz
                rem -= sz
            chunks.append(0)
            big_gif = SAMPLE_GIF[:-1] + bytes(chunks) + b";"

        with open(ev_file, "wb") as ef:
            ef.write(pack_tfrecord(make_scalar_event(time.time(), 0, "episode/eval_score", -21.0)))
            ef.write(pack_tfrecord(make_gif_event(time.time(), 5000, "open_loop", 384, 192, big_gif)))
            ef.write(pack_tfrecord(make_gif_event(time.time(), 10000, "eval_video", 64, 64, SAMPLE_GIF)))
        with open(ld / "metrics.jsonl", "w") as mf:
            mf.write(json.dumps({"step": 0, "episode/eval_score": -21.0, "episode/eval_win_rate": 0.0}) + "\n")
            mf.write(json.dumps({"step": 264, "train/opt/updates": 0.0, "fps/fps": 0}) + "\n")
    return batch


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("root", type=Path, help="Fake world-models root directory")
    ap.add_argument("--steps", type=int, default=20, help="Number of append ticks")
    ap.add_argument("--interval", type=float, default=0.5, help="Seconds between ticks")
    ap.add_argument("--clip-bytes", type=int, default=2_000_000, help="Size of initial open_loop GIF")
    args = ap.parse_args()

    runs = [
        ("bundle_s10", "bundle", 10),
        ("carry_s10", "carry", 10),
        ("slots_s10", "slots", 10),
    ]
    batch = setup_batch(args.root, runs, args.clip_bytes)
    print(f"fake_run ready: {batch}", flush=True)

    for tick in range(1, args.steps + 1):
        time.sleep(args.interval)
        step = tick * 5000
        now = time.time()
        for idx, (name, _, _) in enumerate(runs):
            ld = batch / "logdir" / name
            score = -21.0 + tick * (1.2 + idx * 0.2)
            loss = max(5.0, 200.0 / (tick + 1))
            with open(ld / "metrics.jsonl", "a") as mf:
                mf.write(
                    json.dumps(
                        {
                            "step": step,
                            "episode/eval_score": score,
                            "episode/eval_win_rate": max(0.0, min(1.0, (score + 21) / 42)),
                            "train/opt/loss": loss,
                            "train/loss/image": loss * 0.6,
                            "train/loss/dyn": 1.1,
                            "train/loss/rep": 1.1,
                            "train/opt/grad_scale": 64.0,
                            "fps/fps": 52.0 + idx,
                        }
                    )
                    + "\n"
                )
            with open(batch / "logs" / f"{name}.log", "a") as lf:
                lf.write(f"[{step}] train/opt/loss {loss:.1f} / episode/eval_score {score:.1f}\n")
            ev_files = sorted(ld.glob("events.out.tfevents.*"))
            if ev_files:
                with open(ev_files[-1], "ab") as ef:
                    ef.write(pack_tfrecord(make_scalar_event(now, step, "train/opt/loss", loss)))
                    ef.write(pack_tfrecord(make_gif_event(now, step, "open_loop", 384, 192, SAMPLE_GIF)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
