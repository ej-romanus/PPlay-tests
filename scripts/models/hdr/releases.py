"""Learns the curve of "Like HDR releases" from films that are sold in both ways, and scores it on films it hasn't seen.

    python3 releases.py ANIME OTHERS     needs numpy and scipy
    python3 releases.py titles FRAMES ../../../App/Player/Look/HDRRecipes.json

Both are folders of what PPlay's "HDR training frames" or frames/Take HDR frames.command took, one file for each film: ANIME from Japan, OTHERS
everything else, drawn or filmed. The figures of the last line go into HDRRecipe.swift and into CURVE in quality.py. For anime it says which gamma
comes closest. The app takes 2.2, which is a standard and not learned.

The second way finds a recipe for each title alone. The list says which film has which number at IMDb: add {"film": the file's name, "imdb": "tt..."}
for a new one, and its figures are filled in. A film nobody compared can borrow from others of its studio, once those agree: name their files with it
as "like": [...]. This list stays out of the public copy that is tested at GitHub.
"""
import json
import sys
from multiprocessing import Pool
from pathlib import Path
import numpy as np
from scipy.optimize import minimize
from quality import CURVE, TO_P3, curve, error, itp, level, nits, release

WHITE = np.array([.2126, .7152, .0722], 'f')


def load(path):
    """Up to 80 pictures of a film. Of each, 250 dots from anywhere and 250 from even areas: a dot on an edge was mixed from two tones when the
    picture was made small, which doesn't happen in the app."""
    rows, r = [], np.random.default_rng(0)
    with np.load(path) as f:
        drawn, every = bool(f['drawn']), max(1, len(f['s']) // 80)
        for s, h in zip(f['s'][::every], f['h'][::every]):
            s, h = (s / 65535).astype('f'), (h / 65535).astype('f')
            if s.max() < .08: continue
            y = s @ WHITE
            edge = np.maximum(abs(np.diff(y, axis=0, append=y[-1:])), abs(np.diff(y, axis=1, append=y[:, -1:])))
            edge = np.maximum(edge, np.roll(edge, 1, 0)); edge = np.maximum(edge, np.roll(edge, 1, 1))
            even = np.flatnonzero(edge < .03)
            if len(even) < 200: continue
            of = np.concatenate([r.choice(y.size, 250, replace=False), r.choice(even, 250, replace=len(even) < 250)])
            rows.append([x.reshape(-1, 3)[of] for x in (s, itp(nits(h).clip(0, 1000).astype('f')))] + [level(s, drawn).ravel()[of]])
    return path.stem, drawn, *(np.array(x, 'f').reshape(-1, 2, 250, *x[0].shape[1:]) for x in zip(*rows))


def off(light, real): return error(itp((light * 100).clip(0, 1000).astype('f')), real).mean((0, 2))      # anywhere, and in even areas
def lit(film, figures): return off(film[2]**2.4 @ TO_P3 * curve(film[4], *figures)[..., None], film[3])
def usual(film, gamma): return off(film[2]**gamma @ TO_P3, film[3])


def fit(films):
    def figures(p): p = np.abs(p); return p[0], p[1], max(p[2], .004), p[3], max(p[4], 1)
    few = [[*f[:2], *(x[::2, 1:, ::2] for x in f[2:])] for f in films]
    # The root, so that a film that is unlike the rest counts less than what the rest have in common.
    return figures(minimize(lambda p: np.mean([lit(f, figures(p))[0]**.5 for f in few]), CURVE, method='Nelder-Mead', options=dict(maxiter=220, xatol=.002, fatol=.0015)).x)


def six(p): p = np.abs(p); return p[0].clip(1.8, 3), p[1], p[2], max(p[3], .004), p[4], p[5].clip(1, 20)      # the figures of HDRRecipe
def far(film, p): return off(film[2]**p[0] @ TO_P3 * curve(film[4], *p[1:])[..., None], film[3])
def closest(films):
    return six(min((minimize(lambda p: np.mean([far(f, six(p)) for f in films]), start, method='Nelder-Mead', options=dict(maxiter=900, xatol=.002, fatol=.002))
                    for start in ([2.2, 1, .001, .05, .01, 2], [2.4, 1, .001, .05, .01, 2], [2.4, *CURVE])), key=lambda r: r.fun).x)


def own(films):
    """The recipe that suits these films, and how far off it is. One film: learned from every other picture and scored on the rest. Several by one
    studio, for others of its films: each scored with what was learned from the others."""
    if len(films) == 1:
        half, rest = ([*films[0][:2], *(x[k::2] for x in films[0][2:])] for k in (0, 1))
        score = far(rest, closest([half]))
    else: score = np.mean([far(f, closest([g for g in films if g is not f])) for f in films], 0)
    return [round(float(x), 4) for x in closest(films)], score


def titles(pool, frames, path):
    entries, films = json.loads(path.read_text()), {f[0]: f for f in pool.map(load, sorted(frames.glob('*.npz')))}
    known = [e for e in entries if all(name in films for name in e.get('like', [e['film']]))]
    for entry, (recipe, score) in zip(known, pool.map(own, [[films[name] for name in e.get('like', [e['film']])] for e in known], chunksize=1)):
        entry['recipe'] = recipe
        print(f"  {entry['film']:50} {score[0]:5.1f} anywhere, {score[1]:5.1f} in even areas", recipe)
    path.write_text('[\n' + ',\n'.join('  ' + json.dumps(e) for e in entries) + '\n]\n')
    for name in sorted(set(films) - {e['film'] for e in entries}): print('  not in the list yet:', name)


def show(title, films, score):
    print(f'{title}\n  {"":50} anywhere: plain, ours | even areas: plain, ours')
    for name, (a, b) in [(f[0], s) for f, s in zip(films, score)] + [('all alike', np.mean(score, 0))]: print(f'  {name:50} {a[0]:15.1f} {b[0]:5.1f} | {a[1]:17.1f} {b[1]:5.1f}')


if __name__ == '__main__':
    with Pool() as pool:
        if sys.argv[1] == 'titles': sys.exit(titles(pool, Path(sys.argv[2]), Path(sys.argv[3])))
        anime, others = ([f for f in pool.map(load, sorted(Path(x).glob('*.npz')))] for x in sys.argv[1:3])
        if anime:
            show('Anime, with gamma 2.2', anime, [(usual(f, 2.4), usual(f, 2.2)) for f in anime])
            steps = np.arange(2, 2.61, .05)
            print('  closest gamma:', ', '.join(f'{f[0][:12]} {steps[int(np.argmin([usual(f, g)[1] for g in steps]))]:.2f}' for f in anime))
        if len(others) > 1:
            found = pool.map(fit, [[g for g in others if g is not f] for f in others] + [others])
            show('Everything else, each by a curve learned from the others', others, [(usual(f, 2.4), lit(f, p)) for f, p in zip(others, found)])
            print('  base {:.3f}  shade {:.3f}  foot {:.3f}  white {:.2f}  power {:.2f}'.format(*found[-1]))
