"""How far a picture is from its HDR version, and what SMPVLift makes of it. Linear RGB is in nits."""
import numpy as np

P3_TO_2020 = np.array([[.753833, .198597, .047570], [.045744, .941777, .012479],
                       [-.001210, .017602, .983608]], 'f')
LMS = np.array([[1688, 2146, 262], [683, 2951, 462], [99, 309, 3688]], 'f') / 4096
ITP = np.array([[2048, 2048, 0], [6610/2, -13613/2, 7003/2],
                [17933, -17390, -543]], 'f') / 4096
P3_TO_LMS = (LMS @ P3_TO_2020).T.copy()
TO_P3 = np.array([[.8225929, .177534, 0], [.0331995, .9667835, 0],
                  [.0170854, .0723957, .9103015]], 'f').T.copy()


def nits(pq):
    p = pq**(1/78.84375)
    return 10000 * (np.maximum(0, p - .8359375) / (18.8515625 - 18.6875*p))**(1/.1593017578125)


def itp(rgb):
    p = (np.maximum(rgb @ P3_TO_LMS, 0) * .0001)**.1593017578125
    pq = ((.8359375 + 18.8515625*p) / (1 + 18.6875*p))**78.84375
    return pq @ ITP.T


def error(a, b):
    return np.linalg.norm(a - b, axis=-1) * 720


def smooth(a, b, x):
    t = np.clip((x-a)/(b-a), 0, 1)
    return t*t*(3-2*t)


def level(c, drawn):
    """The tone of each dot. Strong colours count as brighter than they look."""
    high, low = c.max(-1), c.min(-1)
    strong = smooth(.45 if drawn else .6, .9, (high-low) / np.maximum(.001, high)) * (1 if drawn else .5)
    y = c @ np.array([.2126, .7152, .0722], 'f')
    return y + (high - y) * .4 * strong


# Base, shade, foot, white and power of the curve in HDRRecipe.swift, for everything that isn't anime.
CURVE = (1.157, .128, .077, 3.22, 3.76)


def curve(v, base, shade, foot, white, power):
    return base + shade/(v+foot) + white*v.clip(0,1)**power


def release(c, drawn, kind, figures=CURVE):
    """What SMPVLift makes of a picture: 'plain' for the ordinary one at 100 nits, 'anime' or 'others'. In the app the tone of filmed ones is
    evened out over a dot and those around it, which means nothing in pictures this small."""
    if kind == 'anime': return c**2.2 @ TO_P3 * 100
    return c**2.4 @ TO_P3 * 100 * (1 if kind == 'plain' else curve(level(c, drawn), *figures)[..., None])
