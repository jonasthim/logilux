# Duplicate release draft after a tag push

A maintainer published Logilux 0.25.0 from the verified Actions build. The
new tag started the workflow from that tag's commit. Its older publisher
uploaded a second release as a prerelease draft even though the stable
release already existed. The workflow's subsequent tag-based edit returned
the public release URL and left the duplicate draft. The public release
remained available with nine assets and the exact build source commit.
[Public release](https://github.com/jonasthim/logilux/releases/tag/v0.25.0)
· [Tag-triggered run](https://github.com/jonasthim/logilux/actions/runs/48916980233).

The tag workflow checks for a public release before packaging. The publisher
checks the existing releases again and rejects another draft for the same
tag. It resolves the newly created draft's URL to a unique GitHub release
ID and publishes by that ID. A changed tag, an unexpected draft or another
release appearing during upload stops publication before the edit.
[GitHub release API](https://docs.github.com/en/rest/releases/releases#update-a-release).

The packaging tests cover the existing stable release, abandoned draft,
read failure, tag changes, competing publication and the exact draft ID.
The script also exercised its read-only branches against the real 0.25.0
records. The automated rerun skipped publication, the explicit duplicate
request failed, and comparison verified both release IDs and all asset
digests before and afterward.
