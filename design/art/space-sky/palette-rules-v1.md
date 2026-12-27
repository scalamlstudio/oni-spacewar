# Space sky exploration — palette and rules

Three exploratory mood paintings, not production skyboxes or a locked art direction. Natural is the quiet astronomical option; void-violet emphasizes danger; pearl-teal connects most directly to the approved pearl-shell void reference. Each shows a possible fissure against the band. The large painted rifts and bright dense bands are compositional exaggerations; test a smaller, localized fissure and quieter background at battle scale. These are not seamless 360° textures.

## Shader starting points

Hex colors are approximate sRGB art targets, not measured HDR values; convert to linear for lighting and tune after exposure and tone mapping. Strengths are illustrative 0–1 layer weights, not engine-specific settings.

| Option | Background | Band | Haze | Haze strength | Dust lanes | Fissure core / rim / accent |
| --- | --- | --- | --- | --- | --- | --- |
| Natural | `#101820` | `#C5B49C` | `#50656B`, `#805F58` | 0.08–0.18 | `#292528` | `#080D12` / `#C4C3AC` / `#668B85` |
| Void-violet | `#120D1D` | `#A891AE` | `#68425F`, `#75425E` | 0.12–0.24 | `#241925` | `#100713` / `#D2B7B2` / `#C02780` |
| Pearl-teal | `#0B1A1D` | `#AFC3B4` | `#376D69`, `#8D7045` | 0.10–0.20 | `#1D2826` | `#071012` / `#D2CFBA` / `#6BAA9C` |

- Let galaxy data place stars. For visual tint, start with M `#FFB3A0`, K `#FFD0AC`, G `#FFF0D2`, F `#FFF4E7`, A `#F2F5FF`, B `#C8DCFF`, O `#A9C9FF`. Red dwarfs dominate the population but are dim; a few luminous blue-white stars stand out. Apparent visibility also depends on distance and brightness: don't force the visible sky to match population counts.
- Keep the galactic band broad, broken and quieter than action cues; dark dust cuts across the band, with haze fading into large areas of near-black. Haze should not flatten foreground silhouettes or star colors.
- Read the fissure as one directional feature: an asymmetrical dark opening, irregular layered pearl rim and a narrow colored inner seam. Keep the seam distinct from ordinary dust lanes; avoid scattering equally bright fissures around the sky. The painting is mood reference, not a decision about behavior or placement.
- Bloom is a restrained accent, not the source of the shape. Begin with low intensity (0.05–0.15 on a normalized control) and a threshold above ordinary sky and haze; limit radius and keep a dark core and saturated magenta seam visible after tone mapping. Compare bloom off/on at battle scale, especially beside the Hunter: reduce intensity or emissive output if magenta shifts toward white or silhouettes wash out. Calibrate thresholds to the actual HDR exposure rather than treating these numbers as physical units.

## Generation prompts

Built-in image generation, stylized concept art. Shared prompt: painterly natural-history space battle sky, ancient, beautiful and unsettling; pearl-shell detail; sweeping galactic band, nebula haze, dark dust lanes, mostly dim red stars and a few blue-white standouts; a directional asymmetrical dark fissure with pearl-like edges and restrained colored glow; no humans, ships, planets, gore, or text. Natural variant: charcoal blue, ivory band, umber dust and subtle teal fissure. Violet variant: indigo-black, violet and magenta haze, magenta fissure seam. Pearl-teal variant: blue-green black, seafoam and pearl band, muted ochre haze and iridescent shell rim.
