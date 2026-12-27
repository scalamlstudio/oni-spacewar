# Fissure and rings: exploratory handoff

Four rough directions are in `fissure-yellow-pink-options-v1.png`: two yellow and two pink, left to right. They are mood references, not textures or geometry. The illustrated robot and fissure are not at the requested ratio: use the measurement below, not the relative size in the sketches. Both colors remain options.

## Form and motion

Keep TAKOAI-154’s real, twisted 3D opening and deep dark portal interior, with broad, calm asymmetric nacre lips per TAKOAI-157. Avoid fine tangled scribbles, solid bright fill and excess bloom. Use the existing sheet effect as the art source; no new mesh or painted asset is required.

Define robot height H from the actual player mech visual bounds after its 0.5 body scale, excluding engine glow. Put the mech and fissure at the same depth in the review capture. Set the dominant central tear’s tip-to-tip length to approximately 3H; retain its shape proportions and scale all central tear layers together. The previous primary sheet `TEAR_LEN` is 300 world units, and its nominal width is 120, before distortion and rotation; these are sheet dimensions, not measured full effect bounds. Use 300 world units as the old primary tear length and ring maximum diameter, subject to Engineer verifying actual visible bounds. Ring maximum radius therefore 150 world units, not 300. Measure and report the old effect and mech bounds in the implementation as requested in TAKOAI-160.

Emit several complete thin luminous loops from the center with independent random plane orientations. Stagger births so 3–4 rings are visible at different sizes, expanding outward from roughly the central opening to the former 300-unit diameter. Over each lifetime decrease the world-space stroke width and intensity, reaching zero opacity at maximum diameter; avoid abrupt popping. Start with 3 seconds per ring, births every 0.8 seconds, and a width taper from roughly 1% of initial diameter to a fine hairline. These are art starting values for tuning, not a timing lock. Keep ring halos restrained and preserve depth ordering around the tear.

## Color integration

`fissure-yellow-v1.params` and `fissure-pink-v1.params` are sRGB targets based on the TAKOAI-157 pearl tuning. Run from the repository root with `--fissure-params design/art/space-sky/fissure-yellow-v1.params` or the pink equivalent; T reloads that file. M selects built-in moods instead. Apply each preset's accent to the ring emissive core and its rim color to the softer edge; expose intensity so pink remains distinguishable from Hunter magenta and the bloom does not obscure combat. These are unvalidated starting targets, not captured in the current renderer. Engineer owns the animation, scaling, and in-engine comparison; do not load the concept sheet as a game texture.

References: `crates/proto_flight/src/fissure.rs` (`TEAR_LEN`, `SHEETS`, mesh geometry); `crates/proto_flight/src/main.rs` (`MECH_SCALE`, player asset); TAKOAI-154 3D effect and TAKOAI-157 pearl preset and matched view comparisons.

Concept generated with the built-in image generation tool. Prompt: four side-by-side space-battle fissure sketches, two warm yellow and two pink; dark jagged 3D openings, broad pearly lips, angled expanding thin rings, dark stars and a small cute armored robot for scale; ancient natural-history painterly treatment, no humans or gore.
