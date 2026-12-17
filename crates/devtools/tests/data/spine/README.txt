# Spine fixture exports

These files are hand-written in the shape of Spine 4.1 to 4.3's JSON export, as Esoteric Software's public format page describes it, because no free Spine editor can export headlessly. They were made for Linterna's tests and contain no Spine runtime code or Spine example assets. `setup_41.json` is `setup.json` with the 4.1 header and the older `transform` bone key.

Each `<name>.skel.json` beside an export is the importer's output for it with the asset scale the test uses, committed so a change to the importer shows up as a diff.
