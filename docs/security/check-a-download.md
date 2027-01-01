# Check a downloaded file

Each release of Efe after 0.1.0 comes with a proof for each of its files. It says which workflow of this repository built the file, from
which commit and which tag. GitHub makes the proof while it builds the file, and Sigstore, a public service for signatures, keeps a
copy in a log that anybody can read.

**The files of 0.1.0 have no such proof, and they won't get one.** They were out before this existed. For them there are only the
checksums [below](#checksums).

## The proof

You need GitHub's command line tool, [`gh`](https://cli.github.com/), and an account at GitHub, because the tool asks GitHub for the
proof. `gh auth login` signs you in.

In the folder with the downloaded file, here for a version 0.2.0 on Windows:

```sh
gh attestation verify efe-0.2.0-windows-x86_64.zip --repo mertefesensoy/efe --signer-workflow mertefesensoy/efe/.github/workflows/release.yml --source-ref refs/tags/v0.2.0 --deny-self-hosted-runners
```

Put your version in **both** places: the name of the file, and the tag at `--source-ref`. The command ends with exit status 0 if
everything fits. Any other status means: don't use the file, and download it again from the
[releases](https://github.com/mertefesensoy/efe/releases). If it still fails, [tell us](../../SECURITY.md).

Each part of the command asks for something:

| Part | What has to be true |
|---|---|
| the file | Its bytes are exactly those that were built. One changed byte is an error |
| `--repo` | It was built in this repository, and not in a copy of it |
| `--signer-workflow` | The workflow for releases built it, and no other one |
| `--source-ref` | It was built from the tag of that version, and not from some branch |
| `--deny-self-hosted-runners` | One of GitHub's own machines built it |

The command was tried with `gh` 2.108.0 on Linux, on a file of another project that has such a proof. It wasn't tried on Windows or macOS.

Don't leave parts out. With `--repo` alone, a file that any workflow on any branch of this repository signed would pass too.

To see the commit, add `--format json --jq '.[0].verificationResult.signature.certificate.sourceRepositoryDigest'`.

## Checksums

Each release also has `SHA256SUMS.txt`. In the folder with all its files:

```sh
sha256sum --check SHA256SUMS.txt
```

On macOS it is `shasum -a 256 --check SHA256SUMS.txt`. In PowerShell, `Get-FileHash <file>` prints the number, to compare by eye.

This finds a broken download. It doesn't say who made the file: whoever can replace a zip can replace the list beside it too.

## What the proof doesn't say

- **It doesn't say that the program is good.** It says from which source it was built. A fault in the source is in the file too.
- **The files aren't signed for Windows or macOS.** Both systems may still warn about them or block them. That needs a certificate, which Efe doesn't have.
- **It trusts GitHub and Sigstore.** If GitHub's machines or its service for identities were broken into, a wrong proof could look right.
- **It trusts the owner's account.** Whoever may push a tag can build a release, and it gets a right proof.
