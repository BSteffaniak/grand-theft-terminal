"""Infill proposal v1. Output only; never open the accepted map for writing."""
from hashlib import blake2s


def propose(i, j, k):
    x = i * 80 + (24, 56)[k % 2]
    z = j * 80 + (27, 53)[k // 2]
    # Industrial ridges, stepped residential wings, coastal shelters, towers.
    if z < -800:
        bias = 4 if x < -1500 else 6 if x < 0 else 3 if x < 1800 else 7
    else:
        bias = 2 if x < -800 else 5 if x < -240 else 1 if x < 240 else 3 if x < 1200 else 0
    a, b = blake2s(f'gtt:1:{i}:{j}:{k}'.encode(), digest_size=2).digest()
    profile = (bias + (a % 8 if a > 100 else 0)) % 8
    return 'ABCDEFGH'[profile] + '0123456789abcdef'[b % 16]


for j in range(-50, 50):
    print(' '.join(''.join(propose(i, j, k) for k in range(4)) for i in range(-62, 62)))
