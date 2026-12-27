"""Learns how bright a scene is in HDR from three figures of its ordinary picture, and scores that on films it hasn't seen.

    python3 train.py SCENES FILMS [--local FRAMES]     needs numpy and scipy

SCENES comes from collect.py --count 24, FILMS from films.py, FRAMES from frames/Take HDR frames.command. The weights go into SceneWeights.h.
"""
import argparse
from pathlib import Path
import numpy as np
from scipy.optimize import minimize
from quality import P3_TO_LMS, ITP, error, itp, level, nits, release, smooth

DRAWN = ('cosmos', 'sol_levante')
HOLD, SHARE = 10., .7      # how much the weights are held back while learning, and how much of the answer is used. Chosen on the same films.
GRID = np.linspace(-1, 1, 33, dtype='f')


def figures(s):
    y = s @ np.array([.2126, .7152, .0722], 'f')
    bright = (y >= .8).mean()
    guard = smooth(.005, .03, y.mean()) * (1 - smooth(0, .10, bright))
    return np.array([1, (y.mean() - .2) * 5, ((s.max(-1) - s.min(-1)).mean() - .1) * 10, 5 * np.sqrt(bright)]), guard


def look(s, h, drawn, number):
    """The figures, and how far the picture is from the real one for each of 33 brightnesses."""
    shown, _, v = release(s, drawn)
    k = np.random.default_rng(number).choice(v.size, min(v.size, 1024), replace=False)
    target, roll = itp(nits(h).clip(0, 1000)).reshape(-1, 3)[k], 1 - v.ravel()[k].clip(0, 1) ** 4
    x, guard = figures(s)
    return x, guard, error(itp((shown.reshape(-1, 3)[k] * (1 + (np.exp2(GRID[:, None]) - 1) * roll)[..., None]).clip(0, 1000)), target).mean(1)


def sign(s):
    a = np.sqrt(s.mean(-1)).reshape(16, s.shape[0] // 16, 32, s.shape[1] // 32).mean((1, 3)).ravel()
    a = a - a.mean()
    return a / max(np.linalg.norm(a), 1e-3)


def load(scenes, films, local):
    rows, last, scene = [], None, 0
    def add(film, whole, s, h, drawn, shot=''):
        nonlocal last, scene
        a = sign(s)
        if a @ sign(h) < .93 or s.max() < .08: return        # not the same picture, or nothing in it
        if last is None or last[0] != (film, whole) or a @ last[1] < .8: scene += 1
        last = ((film, whole), a)
        rows.append((film, whole, scene, drawn, *look(s, h, drawn, len(rows))))
    for path in sorted(films.glob('*.npz')):
        with np.load(path) as f:
            for s, h in zip(f['s'], f['h']): add(path.stem, True, s.astype('f'), h.astype('f'), path.stem in DRAWN)
    for path in sorted(scenes.glob('*.npz')):
        with np.load(path) as f: film = str(f['shot']).split('/')[0]; add(film, False, f['s'].astype('f'), f['h'].astype('f'), film in DRAWN)
    for path in sorted(local.glob('*.npz')) if local else []:
        with np.load(path) as f:
            for s, h in zip(f['s'], f['h']): add('local ' + path.stem, True, (s / 65535).astype('f'), (h / 65535).astype('f'), bool(f['drawn']))
    return [np.array(x) for x in zip(*rows)]


def weigh(film, scene):
    """Every film counts alike, and a long scene for the root of its pictures."""
    w = np.zeros(len(film))
    for f in np.unique(film):
        m = film == f
        _, back, count = np.unique(scene[m], return_inverse=True, return_counts=True)
        w[m] = 1 / np.sqrt(count[back])
        w[m] /= w[m].sum()
    return w / w.sum()


def at(loss, stops):
    x = np.clip((stops + 1) * 16, 0, 31.999)
    k = x.astype(int)
    row = np.arange(len(k))
    return loss[row, k] * (1 - x + k) + loss[row, k + 1] * (x - k), (loss[row, k + 1] - loss[row, k]) * 16


def fit(x, guard, loss, w):
    def cost(b):
        u = np.clip(x @ b, -1, 1)
        e, slope = at(loss, u * guard)
        return (w * e).sum() + HOLD * (b ** 2).sum(), x.T @ (w * slope * guard * (np.abs(u) < 1)) + 2 * HOLD * b
    return minimize(cost, np.zeros(4), jac=True, method='L-BFGS-B').x * SHARE


if __name__ == '__main__':
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument('scenes', type=Path); ask.add_argument('films', type=Path); ask.add_argument('--local', type=Path)
    a = ask.parse_args()
    film, whole, scene, drawn, x, guard, loss = load(a.scenes, a.films, a.local)
    names, before, after = np.unique(film), at(loss, np.zeros(len(film)))[0], np.zeros(len(film))
    for f in names:
        m = film != f
        b = fit(x[m], guard[m], loss[m], weigh(film[m], scene[m]))
        after[~m] = at(loss[~m], np.clip(x[~m] @ b, -1, 1) * guard[~m])[0]
    print('Curve alone, and with the scenes, for each film by a model that never saw it')
    for kind, words in ((True, 'whole films'), (False, 'the 36 scenes')):
        score = [(f, before[m].mean(), after[m].mean()) for f in names if (m := (film == f) & (whole == kind)).any()]
        for f, p, q in score: print(f'  {f:24} {p:5.1f} {q:5.1f}')
        if score: print(f'{words:26} {np.mean([p for _, p, _ in score]):5.2f} {np.mean([q for _, _, q in score]):5.2f}\n')
    print('static const float sceneWeights[] = {' + ', '.join(f'{w:.4f}f' for w in fit(x, guard, loss, weigh(film, scene))) + '};')
