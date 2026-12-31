# Supported models

**Only AirPods Pro 3 have been tested with a real pair.** Every other entry comes from published research and has been tried with simulated devices only. The table in the code is `app/crates/core/src/models.rs`.

Connecting, handing back and pausing go through Windows and work the same way for every model. What differs is the short message each model broadcasts: battery, charging, and whether it is being worn.

| Model | Number | Built as | Battery | Says if worn | Number found in |
|---|---|---|---|---|---|
| **AirPods Pro 3** | 2027 | buds and case | left, right, case | yes | own test; A, O |
| AirPods | 2002 | buds and case | left, right, case | yes | A, O, H |
| AirPods 2 | 200F | buds and case | left, right, case | yes | A, O |
| AirPods 3 | 2013 | buds and case | left, right, case | yes | A, O |
| AirPods 4 | 2019 | buds and case | left, right, case | yes | A |
| AirPods 4 (ANC) | 201B | buds and case | left, right, case | yes | A |
| AirPods 5 | 2030, 2036 | buds and case | left, right, case | yes | A |
| AirPods Pro | 200E | buds and case | left, right, case | yes | A, O, F |
| AirPods Pro 2 | 2014 | buds and case | left, right, case | yes | A, O |
| AirPods Pro 2 (USB-C) | 2024 | buds and case | left, right, case | yes | A, O |
| AirPods Max | 200A | one piece | one | yes, bit 5 | A, C |
| AirPods Max (USB-C) | 201F | one piece | one | yes, bit 5 | A, C |
| AirPods Max 2 | 202D | one piece | one | yes, bit 1 or 3 | C; A calls it Max (USB-C) |
| Powerbeats Pro | 200B | buds and case | left, right, case | yes (1) | C, O (part of it) |
| Powerbeats Pro 2 | 201D | buds and case | left, right, case | yes (1) | C |
| Beats Fit Pro | 2012 | buds and case | left, right, case | yes (1) | A, C |
| Beats Studio Buds | 2011 | buds and case | left, right, case | no | C |
| Beats Studio Buds + | 2016 | buds and case | left, right, case | no | C |
| Beats Solo Buds | 2026 | buds and case | left, right (2) | no | C |
| Beats Solo3 | 2006 | one piece | one | no | A, C, O, H |
| Beats Solo Pro | 200C | one piece | one | no | C |
| Beats Solo 4 | 2025 | one piece | one | no | C |
| Beats Studio3 | 2009 | one piece | one | no | C, O (part of it) (3) |
| Beats Studio Pro | 2017 | one piece | one | no | C |
| Beats 360 | 2038 | one piece | one | no | C |
| BeatsX | 2005 | neckband | one | no | A, C, O, H |
| Beats Flex | 2010 | neckband | one | no | C, O |
| Powerbeats3 | 2003 | neckband | one | no | A, C, O, H |
| Powerbeats | 200D | neckband | one | no | C |

Sources, read on 25 December 2026, for facts only: **A** AirPodsDesktop, **C** capod, **O** OpenPods, **H** apple_bleee (all GPL-3.0), **F** furiousMAC/continuity (GPL-2.0). No code or picture was taken from them. Numbers are written as Windows shows them; most of these projects write the two halves the other way round.

1. capod lists these models as noticing when they are worn. That they say it in the same two bits as AirPods is assumed: the other projects read those bits for all earbuds alike.
2. Their case has no battery of its own (capod's own note). The app shows a dash.
3. Both projects look at half of the number only. The other half is 20 for every other model.

## How untested models behave

- **Models that do not report wear:** the ear detection settings are hidden.
- **Headphones in one piece:** one battery, no card when a case opens, and their own drawing.
- **Every model except AirPods Pro 3:** the settings show "Not tested with your model yet."
- **Models newer than this list:** treated as earbuds with a case.

## Reporting a model

[CONTRIBUTING.md](CONTRIBUTING.md) describes the ten-minute test. The log holds the first bytes of the broadcast message, so a wrong value can often be corrected without having the model at hand.
