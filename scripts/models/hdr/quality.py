"""SDR/HDR colour measurements for the PPlay release curve. Linear RGB is in nits."""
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
    high, low = c.max(-1), c.min(-1)
    vivid = smooth(.45 if drawn else .6, .9, (high-low) / np.maximum(.001, high))
    strong = vivid * (1 if drawn else .5)
    y = c @ np.array([.2126, .7152, .0722], 'f')
    return y + (high - y) * .4 * strong, strong, y


def release(c, drawn):
    # Mirror SMPVLift at a settled frame, with neutral controls and no 8-bit deband.
    own, strong, y = level(c, drawn)
    v = own
    if not drawn:
        pad = np.pad(c, ((1,1), (1,1), (0,0)), mode='edge')
        around = sum(pad[j:j+len(c), i:i+c.shape[1]] for j in range(3)
                     for i in range(3) if (i,j) != (1,1)) / 8
        v = np.clip(level(around, drawn)[0], own-.04, own+.04)
    bright = (y >= .8).mean(dtype='f')
    mean = y.mean()
    share = (1-.7*smooth(.35,.85,bright)) * (.15+.85*smooth(.004,.03,mean))
    times = 1.6 + .13/(v+.02) + (8.4-.13/1.02)*share*v.clip(0,1)**3.2
    linear = c**2.4
    p3 = linear @ TO_P3
    shown = p3 + (linear - p3) * (.5*strong[...,None])
    if drawn:
        grey = shown @ np.array([.229,.6917,.0793], 'f')
        shown = np.maximum(0, shown + (shown-grey[...,None]) * (.12*smooth(.1,.5,own)[...,None]))
    return shown * (times[...,None]*100), y, v
