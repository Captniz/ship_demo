# Ship AI Demo

This project demonstrates ship NPC behavior trees on a generated hex map. Run
the interactive Bevy demo from the repository root:

```bash
cargo run --bin demo-play
```

Press **Space** to advance one round, **1–9** to trigger the current demo's
events, **D** to switch between Camper, Stalker, and Traitor, and **Q** or
**Escape** to quit. **F1** toggles the free camera. The console shows the
current state, evaluated behavior, and last action.

## Ship behaviors

### Camper

The Camper picks an island and sails to an unoccupied clear-water cell beside
it. If its route is blocked, the island berth is occupied, or it encounters a
hostile ship within bombard range while travelling, it selects another island
(and flees when threatened). At its destination, it camps for up to 10 rounds.
It bombards visible ships in range; after firing, it moves to another clear
coastal cell before firing again. It changes islands when its camp expires or
its berth becomes occupied.

**Event 1** spawns a ship in the Camper's view and bombard range.

### Stalker

The Stalker patrols islands until it sees a ship, then follows that target while
keeping a distance of `bombard range + 2`. It starts bombarding when the target
has visited at least three islands, the stalking has lasted 30 rounds, or the
target has less hull than the Stalker. If the target is outside bombard range
when one of those conditions becomes true, the Stalker approaches first. After
sinking a target, it resumes its island patrol.

**Event 1** spawns a ship that visits islands, **2** spawns a randomly roaming
ship, and **3** spawns a weaker ship.

### Traitor

The Traitor patrols between islands until it sees a ship, then proposes an
alliance. If accepted, it approaches and bombards the ship until it sinks. If
refused, it remembers that ship, resumes roaming, and flees if it gets within
bombard range of the refuser. It does not repeatedly ask a ship that has
already refused.

**Event 1** spawns a stationary ship that refuses the alliance; **2** spawns a
roaming ship that accepts it.

## Islands, wind, and demo scope

Islands heal ships in the game. Ships in these behavior demos use islands as
patrol or camping destinations; hull recovery is not currently simulated by
the Camper, Stalker, or Traitor demos.

Ships move only through clear-water cells and cannot sail in the wind's
direction. When the wind blocks a direct course, the console notes that the
ship is taking an alternate route.
