"""Reconoce una frase corta en español desde el micrófono usando Vosk."""

from __future__ import annotations

import json
import queue
import sys
import time
from pathlib import Path

import sounddevice as sd
from vosk import KaldiRecognizer, Model


BASE_DIR = Path(__file__).resolve().parent
MODEL_DIR = BASE_DIR / "modelo-es"
OUTPUT_FILE = BASE_DIR / "comando_voz.txt"
SAMPLE_RATE = 16_000
TIMEOUT_SECONDS = 5


def main() -> None:
    # Evita que Rust lea un comando antiguo si esta escucha no reconoce nada.
    OUTPUT_FILE.unlink(missing_ok=True)

    audio_queue: queue.Queue[bytes] = queue.Queue()

    def on_audio(indata: bytes, _frames: int, _time_info: object, status: sd.CallbackFlags) -> None:
        if status:
            print(status, file=sys.stderr)
        audio_queue.put(bytes(indata))

    model = Model(str(MODEL_DIR))
    recognizer = KaldiRecognizer(model, SAMPLE_RATE)
    deadline = time.monotonic() + TIMEOUT_SECONDS

    with sd.RawInputStream(
        samplerate=SAMPLE_RATE,
        blocksize=8000,
        dtype="int16",
        channels=1,
        callback=on_audio,
    ):
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                return
            try:
                audio = audio_queue.get(timeout=remaining)
            except queue.Empty:
                return

            if recognizer.AcceptWaveform(audio):
                text = json.loads(recognizer.Result()).get("text", "").strip().lower()
                if text:
                    OUTPUT_FILE.write_text(text, encoding="utf-8")
                    return


if __name__ == "__main__":
    try:
        main()
    except (OSError, sd.PortAudioError) as error:
        # Un problema de micrófono o de archivos se comunica por stderr y con
        # código distinto de cero; la interfaz Rust puede continuar sin voz.
        print(f"Error de captura de voz: {error}", file=sys.stderr)
        raise SystemExit(1)
