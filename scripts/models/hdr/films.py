"""Pairs from four of the films as a whole, one every second or two, as films/<film>.npz with s (SDR) and h (HDR, PQ in P3-D65) of 128 by 64.

    python3 films.py OUT          needs numpy, av, opencv-python-headless and about 4 GB for the three films that are fetched whole

They have the same grades as the scenes of collect.py, which are harder than most of a film. Of Nocturne no other pairs exist.
"""
import sys, urllib.request
from concurrent.futures import ThreadPoolExecutor
from multiprocessing import Pool
from pathlib import Path
import av, cv2, numpy as np
from quality import P3_TO_2020, nits

BASE = 'https://s3.amazonaws.com/download.opencontent.netflix.com/'
W, H = 128, 64
# Name, seconds between pictures, ordinary, HDR, and how much slower the HDR one runs.
FILMS = [('cosmos', 2, 'TechblogAssets/CosmosLaundromat/encodes/CosmosLaundromat_2048x858_24fps_SDR.mp4', 'CosmosLaundromat/CosmosLaundromat_2k24p_HDR_P3PQ.mp4', 1.001),
         ('meridian', 2, 'TechblogAssets/Meridian/encodes/Meridian_3840x2160_5994fps_SDR.mp4', 'Meridian/Meridian_UHD4k5994_HDR_P3PQ.mp4', 1),
         ('sol_levante', 1, 'SolLevante/sdr/SolLevante_SDR_UHD_24fps.mov', 'SolLevante/hdr10/SolLevante_HDR10_r2020_ST2084_UHD_24fps_1000nit.mov', 1),
         ('sparks', 1, 'TechblogAssets/Sparks/encodes/Sparks_4096x2160_5994fps_SDR.mp4', None, 1)]
SPARKS = 'sparks/SPARKS_4K_P3_PQ_4000nits_EXR/SPARKS_P3_PQ_4000nit_%05d.exr'


def pq(light):
    p = (light.clip(0, 10000) / 10000) ** .1593017578125
    return ((.8359375 + 18.8515625 * p) / (1 + 18.6875 * p)) ** 78.84375


def small(frame, wide):
    name = frame.format.name
    bits = 12 if '12' in name else 10 if '10' in name else 8
    planes = [cv2.resize(np.frombuffer(p, 'u1' if bits == 8 else '<u2').reshape(p.height, -1)[:, :p.width].astype('f4'), (W, H), interpolation=cv2.INTER_AREA) / 2 ** (bits - 8)
              for p in frame.planes[:3]]
    y, u, v = (planes[0] - 16) / 219, (planes[1] - 128) / 224, (planes[2] - 128) / 224
    kr, kb = (.2627, .0593) if wide else (.2126, .0722)
    r, b = y + 2 * (1 - kr) * v, y + 2 * (1 - kb) * u
    return np.stack((r, (y - kr * r - kb * b) / (1 - kr - kb), b), -1).clip(0, 1)


def grab(job):
    path, times, wide = job
    film, out = av.open(path), []
    video = film.streams.video[0]
    for t in times:
        film.seek(int(t / video.time_base), stream=video, backward=True)
        frame = next((f for f in film.decode(video) if f.pts is not None and f.pts * video.time_base >= t - 1e-3), None)
        out.append(small(frame, wide) if frame else np.zeros((H, W, 3), 'f4'))
    return out


def pictures(path, times, wide=False):
    with Pool() as pool: return np.array([p for part in pool.map(grab, [(path, x, wide) for x in np.array_split(times, 24)], 1) for p in part], 'f4')


def sparks(number):
    """Not compressed: 2,160 rows, each a number and a size before the blue, green and red halves of 4,096 dots."""
    data = urllib.request.urlopen(BASE + SPARKS % number, timeout=90).read()
    row = 8 + 4096 * 6
    rows = np.frombuffer(data, 'u1', 2160 * row, len(data) - 2160 * row).reshape(2160, row)[::4, 8:].copy().view('<f2')
    return cv2.resize(rows.reshape(540, 3, 4096)[:, ::-1].transpose(0, 2, 1).astype('f4'), (W, H), interpolation=cv2.INTER_AREA)


def main(out):
    out.mkdir(parents=True, exist_ok=True)
    for name, step, ordinary, bright, slower in FILMS:
        if (out / (name + '.npz')).exists(): continue
        def here(key):
            if key.endswith('.mov'): return BASE + key          # ProRes, where every picture can be read by itself
            path = out / Path(key).name
            if not path.exists(): urllib.request.urlretrieve(BASE + key, path)
            return str(path)
        path = here(ordinary)
        video = av.open(path).streams.video[0]
        times = np.arange(1, float(video.duration * video.time_base) - 1, step)
        s = pictures(path, times)
        if bright:
            h = pictures(here(bright), times * slower, name == 'sol_levante')
            if name == 'sol_levante': h = np.array([pq(nits(x) @ np.linalg.inv(P3_TO_2020).T) for x in h], 'f4')
        else:
            with ThreadPoolExecutor(6) as pool: h = np.array(list(pool.map(sparks, np.round(times * 60000 / 1001).astype(int))))
        np.savez(out / (name + '.npz'), s=s, h=h)
        print(name, len(s), flush=True)


if __name__ == '__main__': main(Path(sys.argv[1]))
