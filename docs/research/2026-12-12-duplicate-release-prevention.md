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

Preflight allows manual runs and pull-request previews to continue without a
GitHub release lookup. An unpublished tag proceeds to the build. A deleted
tag, an already-published tag or a failed lookup stops packaging. Publication
depends on the build succeeding, and AUR publication also requires the GitHub
publish job to succeed. The local preflight test exercised all six cases,
using the live release list for published and unused tags.
[GitHub Actions dependencies](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax#jobsjob_idneeds).

The packaging tests cover the existing stable release, abandoned draft,
read failure, tag changes, competing publication and the exact draft ID.
Before publishing, the script reads the draft's assets by ID and requires
the names, upload states and SHA-256 digests of all nine files to match.
The fixture rejects missing, extra, pending and mismatched assets. All nine
API digests on the public 0.26.0 release matched the downloaded files.
[Release asset API](https://docs.github.com/en/rest/releases/assets#list-release-assets)
· [Logilux 0.26.0](https://github.com/jonasthim/logilux/releases/tag/v0.26.0).
The script also exercised its read-only branches against the real 0.25.0
records. The automated rerun skipped publication, the explicit duplicate
request failed, and comparison verified both release IDs and all asset
digests before and afterward.
