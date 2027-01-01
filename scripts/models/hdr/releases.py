"""Learns the curve of "Like HDR releases" from films that are sold in both ways, and scores it on films it hasn't seen.

    python3 releases.py ANIME OTHERS     needs numpy and scipy
    python3 releases.py titles FRAMES ../../../docs/hdr-titles.json ../../../App/Player/Look/HDRRecipes.json

Both are folders of what PPlay's "HDR training frames" or frames/Take HDR frames.command took, one file for each film: ANIME from Japan, OTHERS
everything else, drawn or filmed. The figures of the last line go into HDRRecipe.swift and into CURVE in quality.py. For anime it says which gamma
comes closest. The app takes 2.2, which is a standard and not learned.

The second way finds a recipe for each title alone. The first list says which film has which number at IMDb: add {"film": the file's name, "imdb":
"tt..."} for a new one. A film nobody compared can borrow from others of its studio, once those agree: name their files with it as "like": [...]. The
second list is what the app gets, without the names. Both stay out of the public copy that is tested at GitHub.
"""
import base64
import json
import sys
from multiprocessing import Pool
from pathlib import Path
import numpy as np
from scipy.optimize import minimize
from quality import CURVE, ITP, P3_TO_LMS, TO_P3, curve, error, itp, level, nits, release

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


# A title's colours: how many times as bright its red, green and blue get on top of the curve, for 13 steps of each in the ordinary picture. The app
# reads it as a texture of whole numbers from -127 to 127, which are the logarithm up to TINT.
SIDE, TINT = 13, 1


def corners(s):
    """The eight entries around each colour, and how much each counts."""
    x = s.clip(0, 1) * (SIDE - 1)
    i = np.minimum(x.astype(int), SIDE - 2)
    f = np.stack([1 - x + i, x - i])
    all = [(a, b, c) for a in (0, 1) for b in (0, 1) for c in (0, 1)]
    return (np.stack([((i[:, 2] + c) * SIDE + i[:, 1] + b) * SIDE + i[:, 0] + a for a, b, c in all], 1), np.stack([f[a][:, 0] * f[b][:, 1] * f[c][:, 2] for a, b, c in all], 1))


def tinted(s, light, table):
    i, w = corners(s.reshape(-1, 3))
    return light * np.exp((table[i] * w[..., None]).sum(1)).reshape(light.shape)


def made(film, p): return film[2]**p[0] @ TO_P3 * curve(film[4], *p[1:])[..., None]


# From black to the brightest of 27 colours, white among them.
RAYS = np.stack(np.meshgrid(*[[.4, .7, 1]] * 3), -1).reshape(-1, 1, 3) * np.linspace(0, 1, 129)[:, None]


def rises(p, table):
    """Whether what is brighter in the ordinary picture never gets darker, for each of those colours. A fifth of a nit doesn't show."""
    y = tinted(RAYS, RAYS**p[0] @ TO_P3 * curve(level(RAYS, True), *p[1:])[..., None] * 100, table / 127 * TINT) @ np.array([.229, .692, .079])
    return (np.maximum.accumulate(y, 1) - y).max() < .2


def colours(film, p):
    """The table that brings what the curve makes closest to the real one. It is smooth, and does little with colours that the film doesn't have.
    Where a film's scenes disagree so much that something brighter would get darker, it is smoother, and less of it is taken."""
    s, h, light = (x.reshape(-1, 3).astype(float) for x in (film[2], film[3], made(film, p) * 100))
    real = np.maximum(nits((h @ np.linalg.inv(ITP.T)).clip(0, 1)) @ np.linalg.inv(P3_TO_LMS), .02)
    want, (i, w) = np.log(real / np.maximum(light, .02)).clip(-1.5, 1.5), corners(s)
    straight = np.zeros((SIDE, SIDE))
    for k in range(1, SIDE - 1): straight[k, k - 1:k + 2] = -1, 2, -1
    bent, one = straight.T @ straight, np.eye(SIDE)
    bends = sum(np.kron(np.kron(*pair[:2]), pair[2]) for pair in ((bent, one, one), (one, bent, one), (one, one, bent)))
    # How much a small change of the light shows: hardly in black.
    grey = np.maximum(light @ np.array([.2, .7, .1]), .01)
    shows = np.linalg.norm(itp(np.outer(grey * 1.01, [1, 1, 1])) - itp(np.outer(grey, [1, 1, 1])), axis=-1) * 72000
    counts, size = shows**2 / 3, SIDE**3
    for _ in range(4):
        by = w * counts[:, None]
        pairs = np.bincount((i[:, :, None] * size + i[:, None]).ravel(), (by[:, :, None] * w[:, None]).ravel(), size * size).reshape(size, size)
        wanted = np.stack([np.bincount(i.ravel(), (by * want[:, k, None]).ravel(), size) for k in range(3)], 1)
        def table(smooth, part=1): return (part * np.linalg.solve(pairs + len(s) / 1000 * (smooth * bends + 10 * np.eye(size)), wanted) / TINT * 127).clip(-127, 127).round().astype('i1')
        found = table(100)
        # The plain distance and not its square, so that dots on edges, which don't fit, count less.
        counts = shows**2 / np.maximum(error(itp(tinted(s, light, found / 127 * TINT).clip(0, 1000)), h), 1)
    for smooth, part in ((100, 1), (1000, 1), (10000, 1), (10000, .6), (10000, .3)):
        found = table(smooth, part)
        if rises(p, found): return found
    return found * 0


def coloured(film, p, table): return off(tinted(film[2], made(film, p), table / 127 * TINT), film[3])


def own(films):
    """The recipe that suits these films, its table of colours, and how far off the curve alone is and both together. One film: learned from every
    other picture and scored on the rest. Several by one studio, for others of its films: each scored with what was learned from the others, and
    only the curve."""
    p = closest(films)
    figures = [round(float(x), 4) for x in p]
    if len(films) > 1: return figures, None, [np.mean([far(f, closest([g for g in films if g is not f])) for f in films], 0)]
    half, rest = ([*films[0][:2], *(x[k::2] for x in films[0][2:])] for k in (0, 1))
    q = closest([half])
    scores = [far(rest, q), coloured(rest, q, colours(half, q))]
    # Not where the other half of the film says that it doesn't help.
    return (figures, colours(films[0], p), scores) if scores[1][0] < scores[0][0] else (figures, None, scores[:1])


def titles(pool, frames, names, app):
    entries, films = json.loads(names.read_text()), {f[0]: f for f in pool.map(load, sorted(frames.glob('*.npz')))}
    found = {e['imdb']: e for e in json.loads(app.read_text())}     # those whose pictures aren't here stay as they are
    known = [e for e in entries if all(name in films for name in e.get('like', [e['film']]))]
    for entry, (recipe, table, scores) in zip(known, pool.map(own, [[films[name] for name in e.get('like', [e['film']])] for e in known], chunksize=1)):
        found[entry['imdb']] = {'imdb': entry['imdb'], **({'studio': True} if 'like' in entry else {}), 'recipe': recipe,
                                **({} if table is None else {'tints': base64.b64encode(table.tobytes()).decode()})}
        print(f"  {entry['film']:50}", ' with its colours'.join(f'{a:5.1f} anywhere, {b:5.1f} in even areas' for a, b in scores), recipe)
    app.write_text('[\n' + ',\n'.join('  ' + json.dumps(found[e['imdb']]) for e in entries if e['imdb'] in found) + '\n]\n')
    for name in sorted(set(films) - {e['film'] for e in entries}): print('  not in the list yet:', name)


def show(title, films, score):
    print(f'{title}\n  {"":50} anywhere: plain, ours | even areas: plain, ours')
    for name, (a, b) in [(f[0], s) for f, s in zip(films, score)] + [('all alike', np.mean(score, 0))]: print(f'  {name:50} {a[0]:15.1f} {b[0]:5.1f} | {a[1]:17.1f} {b[1]:5.1f}')


if __name__ == '__main__':
    with Pool() as pool:
        if sys.argv[1] == 'titles': sys.exit(titles(pool, *map(Path, sys.argv[2:5])))
        anime, others = ([f for f in pool.map(load, sorted(Path(x).glob('*.npz')))] for x in sys.argv[1:3])
        if anime:
            show('Anime, with gamma 2.2', anime, [(usual(f, 2.4), usual(f, 2.2)) for f in anime])
            steps = np.arange(2, 2.61, .05)
            print('  closest gamma:', ', '.join(f'{f[0][:12]} {steps[int(np.argmin([usual(f, g)[1] for g in steps]))]:.2f}' for f in anime))
        if len(others) > 1:
            found = pool.map(fit, [[g for g in others if g is not f] for f in others] + [others])
            show('Everything else, each by a curve learned from the others', others, [(usual(f, 2.4), lit(f, p)) for f, p in zip(others, found)])
            print('  base {:.3f}  shade {:.3f}  foot {:.3f}  white {:.2f}  power {:.2f}'.format(*found[-1]))
