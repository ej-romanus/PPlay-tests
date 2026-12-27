"""Sample paired video frames from Netflix Open Content's AOM test material.

Run with Python 3.12, numpy and av. No player, audio, credentials or uploads.
Archives hold individually compressed JPEG 2000 frames in arbitrary order.
Read the ZIP directory and only the requested members, verifying their CRCs.
"""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from io import BytesIO
import argparse
import struct
import subprocess
import zipfile
import zlib
import av
import numpy as np

BASE = 'https://s3.amazonaws.com/download.opencontent.netflix.com/aom_test_materials/'


def fetch(url, byte_range, limit):
    return subprocess.check_output(['curl', '-fsS', '--retry', '3', '--max-time', '90',
                                    '--range', byte_range, '--max-filesize', str(limit), url])


def directory(url):
    size = 196608
    tail = fetch(url, f'-{size}', size)
    # zipfile also handles any ZIP64 size or offset fields for us.
    end = tail.rindex(b'PK\x05\x06')
    offset = struct.unpack_from('<I', tail, end + 16)[0]
    if offset == 0xffffffff:
        offset = struct.unpack_from('<Q', tail, tail.rindex(b'PK\x06\x06') + 48)[0]
    with zipfile.ZipFile(BytesIO(tail)) as z:
        start = offset - z.start_dir
        return {Path(i.filename).name: (start + i.header_offset, i)
                for i in z.infolist() if i.filename.endswith('.j2k')}


def member(url, offset, info):
    assert 0 < info.file_size < 64000000 and info.compress_type in (0, 8)
    limit = info.compress_size + 1024
    raw = fetch(url, f'{offset}-{offset + limit - 1}', limit)
    at = 30 + sum(struct.unpack_from('<HH', raw, 26))
    if raw[:4] != b'PK\x03\x04' or raw[30:30 + len(info.filename)] != info.filename.encode():
        raise ValueError(info.filename)
    data = raw[at:at + info.compress_size]
    if info.compress_type == 8:
        data = zlib.decompressobj(-15).decompress(data, info.file_size + 1)
    if len(data) != info.file_size or zlib.crc32(data) != info.CRC:
        raise ValueError('Bad frame CRC ' + info.filename)
    return data


def sample(a):
    h, w = a.shape[:2]
    return a[np.int32((np.arange(128) + .5) * h / 128)[:, None],
             np.int32((np.arange(256) + .5) * w / 256)]


def plane(p):
    return np.frombuffer(p, '<u2').reshape(p.height, -1)[:, :p.width]


def thumbnail(data, hdr):
    codec = av.CodecContext.create('jpeg2000', 'r')
    codec.options = {'lowres': '2'}
    codec.thread_count = 1
    frame = codec.decode(av.Packet(data))[0]
    if hdr:
        assert frame.format.name == 'rgb48le', frame.format
        # Full-range P3-D65 ST 2084, 12 bits left-aligned in 16.
        return sample(frame.to_ndarray()).astype('f') / 65520
    assert frame.format.name == 'yuv420p10le', frame.format
    y, u, v = [sample(plane(p)).astype('f') for p in frame.planes]
    y, u, v = (y - 64) / 876, (u - 512) / 896, (v - 512) / 896
    return np.stack((y + 1.5748*v, y - .187324*u - .468124*v, y + 1.8556*u), -1).clip(0, 1)


def collect(shot, out, count):
    urls = [BASE + grade + '/' + shot + '.zip' for grade in ['SDR', 'HDR']]
    dirs = [directory(url) for url in urls]
    if not dirs[0] or dirs[0].keys() != dirs[1].keys():
        raise ValueError('Unpaired frames ' + shot)
    keys = sorted(dirs[0])
    for pos in ((np.arange(count) + .5) * len(keys) / count).astype(int):
        key = keys[pos]
        dest = out / (shot.replace('/', '_') + '_' + key[:-4] + '.npz')
        if dest.exists():
            continue
        s, h = [thumbnail(member(url, *d[key]), i == 1)
                for i, (url, d) in enumerate(zip(urls, dirs))]
        r = (np.corrcoef(s.mean(-1).ravel(), h.mean(-1).ravel())[0, 1]
             if s.mean(-1).std() > 1e-6 and h.mean(-1).std() > 1e-6 else 0.)
        np.savez_compressed(dest, s=s.astype('e'), h=h.astype('e'), shot=shot, frame=key)
        print(shot, key, 'correlation %.3f' % r, flush=True)


if __name__ == '__main__':
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('out', type=Path)
    ap.add_argument('--count', type=int, default=6)
    ap.add_argument('--workers', type=int, default=4)
    ap.add_argument('--film', default='')
    args = ap.parse_args()
    args.out.mkdir(exist_ok=True, parents=True)
    shots = Path(__file__).with_name('shots.txt').read_text().splitlines()
    shots = [s for s in shots if s.startswith(args.film)]
    if not shots or not 1 <= args.count <= 40:
        ap.error('Check film or sample count')
    with ThreadPoolExecutor(args.workers) as pool:
        jobs = [pool.submit(collect, shot, args.out, args.count) for shot in shots]
        for job in jobs:
            job.result()
