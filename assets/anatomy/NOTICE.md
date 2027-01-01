# Anatomy models

`head.bin` and `head.json` hold the head models of openVJ's X-Ray effect: eyes, cerebrum,
hindbrain, face muscles, cranium, jaw and skin.

They are the simplified and re-aligned meshes from
[X-Ray Mirror](https://github.com/Hashem-Al-Ghaili/xray-mirror) by Hashem Al-Ghaili (commit
`ffc9ead78c09e2d63493645d001616285d968569`), cut out of its page without the hand bones and
otherwise unchanged. X-Ray Mirror made them from BodyParts3D and credits them so:

> Anatomy models: BodyParts3D, © The Database Center for Life Science, licensed under CC
> Attribution-Share Alike 2.1 Japan. Models were simplified and re-aligned.

These two files are therefore under the Creative Commons Attribution-Share Alike 2.1 Japan
licence: <https://creativecommons.org/licenses/by-sa/2.1/jp/>. They are data files that openVJ
reads at run time, and are not part of openVJ's GPL-licensed code.

[BodyParts3D](https://dbarchive.biosciencedbc.jp/en/bodyparts3d/lic.html) itself is now offered
under CC Attribution 4.0 International.

`head.json` lists each mesh's vertex and index counts, its bounding box (`min`, `size`, in
centimetres) and where its data starts in `head.bin`: 16-bit positions within the bounding box,
then 16-bit triangle indices, little-endian.
