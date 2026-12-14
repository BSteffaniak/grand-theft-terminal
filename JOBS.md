# Street jobs and pixel play

**J** cycles offers and replaces the current job. **X** leaves a job or duel without clearing heat. **F** handles a nearby objective, otherwise your active arcade ability. Yellow gates are goals; green marks home. Leave the train to interact. Timers run even while riding or idle.

Downtown jobs use intersections and turn back at the edge of the street grid. Outside downtown, look for the nearest surveyed road. Local jobs follow its bends and reverse direction if a leg won't fit before the end. Yellow gates face along the road. Flat purchases also use the surveyed roadside. Rail mail and Lantern Drive keep their fixed station and landmark stops.

| Offer | How to play | Base reward |
| --- | --- | --- |
| Ice run | Pick up at a junction or roadside gate, then deliver about 80 m away in 55s. | $145 under 25s, otherwise $100 |
| Taxi | Bring a car, collect a fare and finish within 45s. | $180 plus $2 per remaining whole-clock second |
| Circuit | Start in a car with F. Drive through three gates in 40s total. | $320 under 25s, otherwise $235 |
| Boost | F in an unowned ride starts a 30s getaway and raises heat. | $380 |
| Rail mail | Collect at the nearest Ridge station within 180s. Deliver one stop away in 240s by any mode: budget 120s waiting, 60s riding and 60s for transfers. At either terminal the route turns inward. | $315 |
| Crew | Escort a finisher within 12m while off the train. F restores up to 30 HP to the most injured nearby non-duelist within 8m, once per 5s. | Half base per helper, plus $40 once for the finisher |
| Pixel Pop | Pop three floating candy pixels within 35s. Get within 16m and press F for each. | $120 |
| Relay | At the second gate press F with a Crew player nearby. They receive the last leg and a fresh 90s. You become Crew; escort them to share the payout. | $360 at finish only |
| Lantern Drive | Reach the pilot start (−480, 80) within 600s. Press F in a car, then drive through the 13 ordered terrain gates to (480, 160) within 300s. Exiting ends the run. | $900 under 180s, otherwise $700 |
| Duel | Available only with server PvP. Both players must select Duel, be on foot without heat and more than 35m from spawn. X opts out. | +1 score for a win, no cash |

## Prism and Mint Pixel

The floating pixel blaster dims while recharging. Prism makes a pink trail and expanding pixel burst. Pop recharges in 0.5s; a duel tag costs the nearest eligible rival within 14m 25 HP and recharges in 0.8s. Duel health bars turn red at 25 HP. Mint Pixel flashes green for Crew recovery. Heat takes priority over these powers: F within 15m repels the flashing patrol cruiser with a cyan burst (3s recharge). Contract hand-ins still take priority. No PvP is needed to earn cash.

## Vehicles, recovery and home

**E** enters a nearby accessible car or exits when nearly stopped. If a door is blocked, another side is tried; if no safe exit is found, you stay seated. Parking and recovery leave the vehicle in place, including off-road. Moving traffic brings heat; parked loaners are free. **B** buys a ride for $350. **K** recalls owned cars in rotation to open ground beside you, including off-road. Delivery checks the approach, support height, car footprint and nearby occupants. If no space is clear, the vehicle and garage order stay put. Another player's occupied or owned ride is unavailable. **H** buys a street-side flat for $750, then locates it or restores full HP there. Ownership adds $30 to your finished jobs.

Patrol contact drains HP. Heat fades faster at distance. Outside heat and Duel, recover 2 HP per second. At zero HP you return to home or spawn at 100 HP, leaving your ride parked and ending the job. Arrest costs up to $35 per heat level, capped by available cash. Owned cars remain yours. Duels and ordinary recovery are free.

## Scope and checks

`PATH=/usr/bin:$PATH cargo test --offline jobs` exercises the rules, not a live route. Patrols are visual pursuit actors, not traffic cars: they follow directly without street pathfinding or collision. Pixel effects are short-lived block geometry; interactions use proximity and height, not occlusion. Crew is a public role rather than a private party. Flats are street markers, not interiors.
