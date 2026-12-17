# DragonBones fixture exports

These files are hand-written in the shape of DragonBones 5.5's JSON export (`_ske.json`), as the public format document in the DragonBones Tools repository describes it, because no DragonBones editor runs headlessly. They were made for Linterna's tests and contain no DragonBones runtime code or DragonBones example assets. The `"hand-written"` value of each file's top-level `"name"` key marks it.

Each `<name>.skel.json` beside an export is the importer's output for it with the asset scale the test uses, committed so a change to the importer shows up as a diff.
