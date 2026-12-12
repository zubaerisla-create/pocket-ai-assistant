"""Reads text aloud on this machine, with the same API as Piper's server.

Bangla is read by a VITS voice trained on Bangladeshi speakers
(EMTIAZZ/bangladeshi-bangla-tts-vits), which sounds far more natural than
Piper's. English, or Bangla when that voice is missing, is read by Piper.

POST /synthesize {"text": "...", "voice": "..."} answers with a WAV file.
"""

import argparse
import io
import json
import re
import threading
import wave
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import numpy as np
import torch

MAX_CHARS = 4000
BANGLA = re.compile(r"[ঀ-৿]")
DIGITS = str.maketrans("0123456789", "০১২৩৪৫৬৭৮৯")
# Pieces this long or shorter are read in one go; longer text is split at
# sentence ends, so one long answer does not wait on one long pass.
SENTENCE = re.compile(r"(?<=[।?!.])\s+")
PAUSE_SECONDS = 0.18


class BanglaVoice:
    def __init__(self, folder: Path, threads: int):
        from TTS.utils.synthesizer import Synthesizer

        torch.set_num_threads(threads)
        self.synth = Synthesizer(
            tts_checkpoint=str(folder / "model.pth"),
            tts_config_path=str(folder / "config.json"),
            use_cuda=False,
        )
        self.rate = self.synth.output_sample_rate
        allowed = self.synth.tts_config.characters
        self.known = set(allowed.characters) | set(allowed.punctuations) | {allowed.eos}
        self.lock = threading.Lock()

    def clean(self, text: str) -> str:
        text = text.translate(DIGITS).replace("\n", "। ")
        # Characters the voice was not trained on are dropped, not mumbled.
        text = "".join(c if c in self.known else " " for c in text)
        return re.sub(r"\s+", " ", text).strip()

    def wav(self, text: str) -> bytes:
        pieces = [p for p in (self.clean(s) for s in SENTENCE.split(text)) if p.strip(" ।,.?!-")]
        if not pieces:
            raise ValueError("nothing to read")
        gap = np.zeros(int(self.rate * PAUSE_SECONDS), dtype=np.float32)
        parts = []
        with self.lock, torch.inference_mode():
            for piece in pieces:
                if piece[-1] not in "।?!":
                    piece += "।"
                parts += [np.asarray(self.synth.tts(piece), dtype=np.float32), gap]
        audio = np.clip(np.concatenate(parts[:-1]), -1, 1)
        out = io.BytesIO()
        with wave.open(out, "wb") as file:
            file.setnchannels(1)
            file.setsampwidth(2)
            file.setframerate(self.rate)
            file.writeframes((audio * 32767).astype(np.int16).tobytes())
        return out.getvalue()


class PiperVoices:
    def __init__(self, folder: Path):
        self.folder = folder
        self.loaded = {}
        self.lock = threading.Lock()

    def wav(self, text: str, name: str) -> bytes:
        from piper import PiperVoice

        with self.lock:
            if name not in self.loaded:
                model = self.folder / f"{name}.onnx"
                if not model.is_file():
                    raise ValueError("unknown voice")
                self.loaded[name] = PiperVoice.load(str(model))
            voice = self.loaded[name]
            out = io.BytesIO()
            with wave.open(out, "wb") as file:
                voice.synthesize_wav(text, file)
            return out.getvalue()


def serve(args):
    bangla = None
    if (args.bangla / "model.pth").is_file():
        bangla = BanglaVoice(args.bangla, args.threads)
        bangla.wav("হ্যালো।")  # The first pass is slow: do it before anyone waits.
    piper = PiperVoices(args.voices)

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            self.answer(200, b"ok", "text/plain")

        def do_POST(self):
            if self.path != "/synthesize":
                return self.answer(404, b"not found", "text/plain")
            try:
                size = int(self.headers.get("Content-Length", "0"))
                if not 0 < size <= MAX_CHARS * 8:
                    raise ValueError("too long")
                body = json.loads(self.rfile.read(size))
                text = str(body.get("text", "")).strip()[:MAX_CHARS]
                voice = str(body.get("voice") or args.default_voice)
                if not text or not re.fullmatch(r"[\w.-]+", voice):
                    raise ValueError("bad request")
                if bangla and BANGLA.search(text):
                    audio = bangla.wav(text)
                else:
                    audio = piper.wav(text, voice)
            except (ValueError, json.JSONDecodeError) as error:
                return self.answer(400, str(error).encode(), "text/plain")
            except Exception as error:  # noqa: BLE001 - one bad request must not stop the server
                self.log_error("speech failed: %r", error)
                return self.answer(500, b"speech failed", "text/plain")
            self.answer(200, audio, "audio/wav")

        def answer(self, status, body, kind):
            self.send_response(status)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *_):
            pass

    print(f"voice server ready, natural Bangla: {bool(bangla)}", flush=True)
    ThreadingHTTPServer((args.host, args.port), Handler).serve_forever()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--host", default="0.0.0.0")
    parser.add_argument("--port", type=int, default=5000)
    parser.add_argument("--voices", type=Path, default=Path("/voices"))
    parser.add_argument("--bangla", type=Path, default=Path("/bangla"))
    parser.add_argument("--default-voice", default="en_US-lessac-medium")
    parser.add_argument("--threads", type=int, default=4)
    serve(parser.parse_args())
