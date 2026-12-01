---
name: effects-compositing
description: Implement validated effects consistently in preview and export.
license: MIT
---
# Effects and Compositing

## Purpose
Share deterministic FFmpeg effect definitions across preview and export.

## Playbook
1. Validate effect ranges.
2. Implement a shared filter definition.
3. Apply it to preview and export.
4. Verify synthetic pixel or frame behavior.

## Rules
- Project values persist with the clip.
- Unsupported values fail explicitly.
- Preview and export use identical effect semantics.

## Proof
- Synthetic media proves brightness, contrast or rotation behavior in both paths.
