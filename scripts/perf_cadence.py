"""Strict cadence budgets on observed delivery intervals (integer ns)."""

NS = 1_000_000_000
MS = 1_000_000
RATES = (30, 60, 120)


def cadence(gaps):
    """Flat numeric fields so PTY run medians and phase comparisons still work."""
    metrics = {}
    for hz in RATES:
        # Keep fractional periods exact until reporting. Early gaps never
        # cancel late ones; coalesced deliveries count towards absolute jitter.
        errors = [hz * gap - NS for gap in gaps]
        late = [error for error in errors if error > 0]
        key = f'{hz}hz'
        metrics[f'over_{key}'] = len(late)
        metrics[f'over_{key}_pct'] = 100 * len(late) / len(errors) if errors else None
        metrics[f'excess_{key}_ms'] = sum(late) / (hz * MS)
        jitter = sorted(map(abs, errors))
        for p in (50, 95, 99, 100):
            index = (len(jitter) * p - 1) // 100
            metrics[f'p{p}_abs_jitter_{key}_us'] = jitter[index] / (hz * 1000) if jitter else None
    return metrics
