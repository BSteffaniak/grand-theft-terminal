# Street jobs and pixel play

**J** cycles offers and replaces the current job. **X** leaves a job or duel without clearing heat. **F** handles a nearby objective, otherwise your active arcade ability. Yellow gates are goals; green marks home. Leave the train to interact. Timers run even while riding or idle.

| Offer | How to play | Base reward |
| --- | --- | --- |
| Ice run | Pick up at a junction, deliver one block away in 55s. | $145 under 25s, otherwise $100 |
| Taxi | Bring a car, collect a fare and finish within 45s. | $180 plus $2 per remaining whole-clock second |
| Circuit | Start in a car with F. Drive through three gates in 40s total. | $320 under 25s, otherwise $235 |
| Boost | F in an unowned ride starts a 30s getaway and raises heat. | $380 |
| Rail mail | Collect near a station and deliver one stop away in 150s by any mode. | $315 |
| Crew | Escort a finisher within 12m while off the train. F restores up to 30 HP to the most injured nearby non-duelist within 8m, once per 5s. | Half base per helper, plus $40 once for the finisher |
| Pixel Pop | Pop three floating candy pixels within 35s. Get within 16m and press F for each. | $120 |
| Relay | At the second gate press F with a Crew player nearby. They receive the last leg and a fresh 90s. You become Crew; escort them to share the payout. | $360 at finish only |
| Duel | Available only with server PvP. Both players must select Duel, be on foot without heat and more than 35m from spawn. X opts out. | +1 score for a win, no cash |

## Prism and Mint Pixel

The floating pixel blaster dims while recharging. Prism makes a pink trail and expanding pixel burst. Pop recharges in 0.5s; a duel tag costs the nearest eligible rival within 14m 25 HP and recharges in 0.8s. Duel health bars turn red at 25 HP. Mint Pixel flashes green for Crew recovery. Heat takes priority over these powers: F within 15m repels the flashing patrol cruiser with a cyan burst (3s recharge). Contract hand-ins still take priority. No PvP is needed to earn cash.

## Vehicles, recovery and home

**E** enters a nearby available car or exits at low speed. Moving traffic brings heat; parked loaners are free. **B** buys a ride for $350. **K** recalls owned cars in rotation to a clear curb. Another player's occupied or owned ride is unavailable. **H** buys a street-side flat for $750, then locates it or restores full HP there. Ownership adds $30 to your finished jobs.

Patrol contact drains HP. Heat fades faster at distance. Outside heat and Duel, recover 2 HP per second. At zero HP you return to home or spawn at 100 HP, leaving your ride parked and ending the job. Arrest costs up to $35 per heat level, capped by available cash. Owned cars remain yours. Duels and ordinary recovery are free.

## Scope and checks

`PATH=/usr/bin:$PATH cargo test --offline jobs` exercises the rules, not a live route. Patrols are visual pursuit actors, not traffic cars: they follow directly without street pathfinding or collision. Pixel effects are short-lived block geometry; interactions use proximity and height, not occlusion. Crew is a public role rather than a private party. Flats are street markers, not interiors.
