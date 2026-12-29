#!/usr/bin/env python3
"""Makes App/Player/Tracks/Speech.bin from silero_vad_16k.safetensors, which is in the package silero-vad 6.3 on PyPI.

    scripts/models/speech.py silero_vad_16k.safetensors App/Player/Tracks/Speech.bin
"""
import json
import struct
import sys

import numpy as np

raw = open(sys.argv[1], "rb").read()
size = struct.unpack("<Q", raw[:8])[0]
names = json.loads(raw[8:8 + size])


def numbers(name):
    entry = names[name]
    begin, end = entry["data_offsets"]
    return np.frombuffer(raw[8 + size + begin:8 + size + end], "<f4").reshape(entry["shape"])


parts = []
for layer in ("conv1", "conv2", "conv3", "conv4"):
    parts += [numbers(layer + ".weight").transpose(2, 1, 0), numbers(layer + ".bias")]
parts += [numbers("lstm_cell.weight_ih").T, numbers("lstm_cell.weight_hh").T, numbers("lstm_cell.bias_ih") + numbers("lstm_cell.bias_hh"),
          numbers("final_conv.weight"), numbers("final_conv.bias")]
with open(sys.argv[2], "wb") as file:
    file.write(b"SPN1")
    for part in parts:
        file.write(part.astype("<f2").tobytes())
