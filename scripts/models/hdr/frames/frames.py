"""Takes tiny pictures from two copies of the same film, an ordinary one and one in HDR, to teach PPlay how HDR versions are made.

    python3 frames.py ORDINARY HDR NAME OUT [--drawn]

It finds out by itself which moments belong together, also when one copy starts later or has other black bars. What it keeps are up to 240
pictures of 128 by 64 dots of each copy. No sound, no names of files, nothing is sent anywhere.
"""
import argparse, re, sys, time
from pathlib import Path
import av, numpy as np

W, H, MOST = 128, 64, 240
P3_TO_2020 = np.array([[.753833, .198597, .047570], [.045744, .941777, .012479], [-.001210, .017602, .983608]])
SDR, HDR = {'yuv420p': 8, 'yuv420p10le': 10}, {'yuv420p10le': 10, 'yuv420p12le': 12}


class Problem(Exception):
    pass


def nits(p):
    p = p ** (1 / 78.84375)
    return 10000 * (np.maximum(0, p - .8359375) / (18.8515625 - 18.6875 * p)) ** (1 / .1593017578125)


def pq(light):
    p = (light.clip(0, 10000) / 10000) ** .1593017578125
    return ((.8359375 + 18.8515625 * p) / (1 + 18.6875 * p)) ** 78.84375


class Film:
    def __init__(self, path):
        self.file = av.open(str(path))
        if not self.file.streams.video: raise Problem(f'{Path(path).name} has no picture.')
        self.video = self.file.streams.video[0]
        codec = self.video.codec_context
        codec.thread_type = 'AUTO'
        self.start = float((self.video.start_time or 0) * self.video.time_base)
        self.length = float(self.file.duration or 0) / av.time_base
        if self.length < 60: raise Problem(f'{Path(path).name} is too short, or cut off.')
        self.isHDR = codec.color_trc == 16
        self.space = codec.colorspace
        self.rate = float(self.video.average_rate or 24)
        self.box = None

    def formats(self): return HDR if self.isHDR else SDR

    def seek(self, at): self.file.seek(max(0, int((at + self.start) / self.video.time_base)), stream=self.video, backward=True)

    def key(self, at):
        """The keyframe before this moment."""
        self.seek(at)
        self.video.codec_context.skip_frame = 'NONKEY'
        try:
            for frame in self.file.decode(self.video): return frame
        except av.error.FFmpegError: pass

    def around(self, first, last):
        self.seek(first)
        self.video.codec_context.skip_frame = 'DEFAULT'
        try:
            for frame in self.file.decode(self.video):
                at = self.time(frame)
                if at > last: return
                if at >= first: yield at, frame
        except av.error.FFmpegError: return

    def time(self, frame): return float(frame.pts * self.video.time_base) - self.start

    def light(self, frame, w=W, h=H, whole=False):
        """The brightness alone, small."""
        plane = frame.planes[0]
        bits = self.formats().get(frame.format.name)
        if not bits: raise Problem(f'This kind of picture ({frame.format.name}) isn’t supported.')
        return small(rows(plane, bits), w, h, None if whole else self.box) / 2 ** (bits - 8)

    def picture(self, frame):
        bits = self.formats()[frame.format.name]
        y, u, v = [small(rows(p, bits), W, H, self.box) / 2 ** (bits - 8) for p in frame.planes[:3]]
        y, u, v = (y - 16) / 219, (u - 128) / 224, (v - 128) / 224
        kr, kb = (.2627, .0593) if self.isHDR else (.2126, .0722)
        r, b = y + 2 * (1 - kr) * v, y + 2 * (1 - kb) * u
        rgb = np.stack((r, (y - kr * r - kb * b) / (1 - kr - kb), b), -1).clip(0, 1)
        return pq(nits(rgb) @ np.linalg.inv(P3_TO_2020).T) if self.isHDR else rgb


def rows(plane, bits):
    kind = 'u1' if bits == 8 else '<u2'
    return np.frombuffer(plane, kind).reshape(plane.height, -1)[:, :plane.width]


def small(a, w, h, box):
    """Averages up to 4 by 4 dots spread over each field, which is as good as all of them and much faster."""
    height, width = a.shape
    top, bottom, left, right = box or (0, 1, 0, 1)
    def places(n, low, high, size): return ((low + (np.arange(n * 4) + .5) / (n * 4) * (high - low)) * size).astype(int).clip(0, size - 1)
    return a[places(h, top, bottom, height)[:, None], places(w, left, right, width)].astype('f4').reshape(h, 4, w, 4).mean((1, 3))


def edges(film, looks):
    """Where the picture itself is, without black bars."""
    most = np.max([film.light(f, 320, 180, True) for f in looks], 0)
    lit = most > 16 + (6 if not film.isHDR else 14)
    down, across = np.flatnonzero(lit.mean(1) > .25), np.flatnonzero(lit.mean(0) > .25)
    if len(down) < 60 or len(across) < 100: raise Problem('Nearly everything in this film is black.')
    def side(first, last, size): return (first / size if first > 1 else 0, (last + 1) / size if last < size - 2 else 1)
    return side(down[0], down[-1], 180) + side(across[0], across[-1], 320)


def sign(light):
    """What a picture looks like whatever its brightness."""
    a = np.sqrt(np.maximum(light - 16, 0)).reshape(16, 4, 32, 4).mean((1, 3)).ravel()
    a = a - a.mean()
    size = np.linalg.norm(a)
    return a / size if size > 1.5 else None


def index(film, step, words):
    at, signs, last = [], [], -1
    for n, t in enumerate(np.arange(step / 2, film.length - 1, step)):
        if n % 50 == 0: print(f'\r{words}: {int(100 * t / film.length)}%   ', end='', flush=True)
        frame = film.key(t)
        if frame is None or frame.pts is None or film.time(frame) <= last: continue
        last = film.time(frame)
        s = sign(film.light(frame))
        if s is not None: at.append(last); signs.append(s)
    print(f'\r{words}: done   ')
    if len(at) < 20: raise Problem('Too little can be seen in this copy.')
    return np.array(at), np.array(signs)


def offsets(ordinary, bright):
    """How much later the HDR copy shows the same. Copies that were cut differently have more than one answer."""
    (ta, a), (tb, b) = ordinary, bright
    like = a @ b.T
    i, j = np.where(like > .93)
    if len(i) < 8: raise Problem('The two copies don’t look like the same film.')
    apart = tb[j] - ta[i]
    found, left = [], np.ones(len(apart), bool)
    for _ in range(4):
        if left.sum() < 8: break
        # A long still scene can suggest anything, so each moment has one vote.
        cells = np.round(apart[left] / 2).astype(int)
        votes = {}
        for cell, moment in zip(cells, i[left]):
            for near in (cell - 1, cell, cell + 1): votes.setdefault(near, set()).add(moment)
        best = max(votes, key=lambda c: len(votes[c]))
        if len(votes[best]) < max(8, .02 * len(ta)): break
        near = np.abs(apart - best * 2) <= 4
        found.append(float(np.median(apart[near & left])))
        left &= ~near
    if not found: raise Problem('The two copies don’t run alike.')
    return found


def match(ordinary, bright, frame, moves):
    """The moment of the ordinary copy that shows the same picture."""
    t, want = bright.time(frame), sign(bright.light(frame))
    if want is None: return None
    best = (0, None)
    for move in moves:
        reach = 4 if move is not match.sure else .35
        near = []
        for at, other in ordinary.around(t - move - reach, t - move + reach):
            s = sign(ordinary.light(other))
            if s is not None: near.append((float(s @ want), at))
        if not near: continue
        like, at = max(near)
        if like > best[0]: best = (like, at, move)
        if like > .975: break
    if best[1] is None or best[0] < .95: return None
    like, at, move = best
    return like, at


def collect(ordinary, bright, name, out, drawn):
    a, b = Film(ordinary), Film(bright)
    if a.isHDR and not b.isHDR: a, b = b, a
    if a.isHDR or not b.isHDR: raise Problem('One copy has to be ordinary and the other in HDR10. Dolby Vision without HDR10 (profile 5) can’t be read.')
    if b.space not in (9, 2, 0): raise Problem('This kind of HDR isn’t supported.')
    began = time.time()
    for film in (a, b): film.box = edges(film, [f for t in np.linspace(.08, .85, 24) if (f := film.key(film.length * t)) is not None])
    shape = [(f.box[3] - f.box[2]) * f.video.codec_context.width / ((f.box[1] - f.box[0]) * f.video.codec_context.height) for f in (a, b)]
    if abs(shape[0] / shape[1] - 1) > .03: raise Problem(f'The two copies show different parts of the picture ({shape[0]:.2f} and {shape[1]:.2f} to 1).')
    step = max(1, min(6, a.length / 700))
    one, two = index(a, step, 'Looking at the ordinary copy'), index(b, step, 'Looking at the HDR copy')
    moves = offsets(one, two)
    # Scenes far apart in time first, and never twice nearly the same picture.
    picks, seen = [], []
    for k in np.linspace(0, len(two[0]) - 1, min(len(two[0]), MOST * 2)).astype(int):
        if all(two[1][k] @ s < .985 for s in seen[-3:]): picks.append(two[0][k]); seen.append(two[1][k])
    picks = [picks[k] for k in np.unique(np.linspace(0, len(picks) - 1, min(len(picks), int(MOST * 1.25))).astype(int))]
    S, L, T, A, likes = [], [], [], [], []
    match.sure = None
    for n, t in enumerate(picks):
        if n % 5 == 0: print(f'\rLining up: {int(100 * n / len(picks))}%, {len(S)} pairs   ', end='', flush=True)
        frame = b.key(t + .01)
        if frame is None: continue
        found = match(a, b, frame, moves)
        if not found: continue
        like, at = found
        exact = b.time(frame) - at
        # What fits once is tried first, and close by, for the next ones.
        if match.sure is None or abs(exact - match.sure) > .2:
            moves = [exact] + [m for m in moves if abs(m - exact) > .2][:4]
            match.sure = moves[0]
        same = next((f for x, f in a.around(at - .001, at + .5) if abs(x - at) < .002), None)
        if same is None: continue
        S.append(a.picture(same)); L.append(b.picture(frame)); T.append(b.time(frame)); A.append(at); likes.append(like)
        if len(S) >= MOST: break
    print(f'\rLining up: done, {len(S)} pairs in {int(time.time() - began)} seconds   ')
    if len(S) < 20: raise Problem('Too few pictures could be lined up. Nothing was saved.')
    out.mkdir(parents=True, exist_ok=True)
    file = out / (name + '.npz')
    np.savez_compressed(file, s=np.round(np.array(S) * 65535).astype('u2'), h=np.round(np.array(L) * 65535).astype('u2'), t=np.array(T, 'f4'), at=np.array(A, 'f4'), like=np.array(likes, 'f4'), film=name, drawn=drawn)
    print(f'Saved {file.name}, {file.stat().st_size / 1e6:.0f} MB')
    return file


if __name__ == '__main__':
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument('ordinary', type=Path); ask.add_argument('hdr', type=Path); ask.add_argument('name'); ask.add_argument('out', type=Path); ask.add_argument('--drawn', action='store_true')
    a = ask.parse_args()
    name = re.sub('[^a-z0-9]+', '-', a.name.lower()).strip('-')[:48] or 'film'
    try: collect(a.ordinary, a.hdr, name, a.out, a.drawn)
    except Problem as problem: sys.exit(f'\n{problem}')
    except av.error.FFmpegError as error: sys.exit(f'\nA file couldn’t be read: {error.strerror}')
