# Check a downloaded file

The workflow for releases, as it is now, makes a proof for each file. It says which workflow of this repository built the file, from
which commit and which tag. The workflow signs it right after the files are built and tested, and GitHub keeps it. Sigstore, a public
service for signatures, writes down when it was signed and by which run, in a log that anybody can read and nobody can delete from.

**A version that an older workflow made has no such proof, and won't get one.** That is so for 0.1.0. For such files there are
only the checksums [below](#checksums). [The changelog](../../CHANGELOG.md) says with which version the proofs begin.

## The proof

You need GitHub's command line tool, [`gh`](https://cli.github.com/), in version 2.68.0 or newer, and an account at GitHub, because the
tool asks GitHub for the proof. `gh --version` shows the version: an older one says `unknown flag: --source-ref`. `gh auth login` signs you in.

In the folder with the downloaded file, here for a version 0.2.0 on Windows:

```sh
gh attestation verify efe-0.2.0-windows-x86_64.zip --repo mertefesensoy/efe --signer-workflow mertefesensoy/efe/.github/workflows/release.yml --source-ref refs/tags/v0.2.0 --deny-self-hosted-runners
```

Put your version in **both** places: the name of the file, and the tag at `--source-ref`. The command ends with exit status 0 if
everything fits. Right after it, `echo $?` shows the status on Linux, macOS and in Git Bash, and `$LASTEXITCODE` shows it in PowerShell. Any
other number means: don't use the file, and download it again from the
[releases](https://github.com/mertefesensoy/efe/releases). If it still fails, [tell us](../../SECURITY.md).

**Look at the name of the file too.** The proof belongs to the bytes, and not to the name. A right file of Efe for another system
passes under any name. And a file can have a proof without ever being released: the workflow signs before it makes the release. So the file
has to come from the page of releases, and its checksum has to stand [beside its name](#checksums) there.

Each part of the command asks for something:

| Part | What has to be true |
|---|---|
| the file | Its bytes are exactly those that were built. One changed byte is an error |
| `--repo` | It was built in this repository, and not in a copy of it |
| `--signer-workflow` | The workflow for releases built it, and no other one |
| `--source-ref` | It was built from the tag of that version, and not from some branch |
| `--deny-self-hosted-runners` | One of GitHub's own machines built it |

The command was tried on files of other projects that have such a proof: with `gh` 2.108.0 on Linux, and with 2.107.0 on Windows, in
Git Bash and PowerShell. It wasn't tried on macOS.

Don't leave parts out. With `--repo` alone, a file that any workflow on any branch of this repository signed would pass too.

To see the commit, add `--format json --jq '.[0].verificationResult.signature.certificate.sourceRepositoryDigest'`.

## Checksums

Each release also has `SHA256SUMS.txt`, with the number of each zip. Download it into the same folder as your zip. Then, on Linux:

```sh
sha256sum --check --ignore-missing SHA256SUMS.txt
```

On macOS:

```sh
shasum -a 256 --check --ignore-missing SHA256SUMS.txt
```

It has to print the name of your zip and `OK`. `--ignore-missing` leaves out the zips that you didn't download. If your browser has unpacked the zip and
thrown it away, there is nothing left to check: download it again with `curl -LO` and its address.

In PowerShell, here for a version 0.2.0:

```powershell
$zip = "efe-0.2.0-windows-x86_64.zip"
(Get-Content SHA256SUMS.txt) -contains "$((Get-FileHash $zip).Hash.ToLower())  $zip"
```

It has to print `True`.

This finds a broken download and a wrong name. It doesn't say who made the file: whoever can replace a zip can replace the list beside it too.

The commands for Linux and PowerShell were tried with a list and one file of it. The one for macOS wasn't.

## GitHub's own proof of a release

Each release after 0.1.0 is locked when it is published: nobody can change its files or its tag any more. GitHub then makes a proof of its own, with the
names and the checksums of all files. With `gh` 2.81.0 or newer, here for a version 0.2.0:

```sh
gh release verify v0.2.0 --repo mertefesensoy/efe
gh release verify-asset v0.2.0 efe-0.2.0-windows-x86_64.zip --repo mertefesensoy/efe
```

The first prints each name with its checksum. The second looks whether your file is one of them, by its bytes and not by its name.

This says that the file is in the release. It doesn't say how it was built, so it doesn't replace the proof above. For 0.1.0 there is none. The first command
was tried with a release of `cli/cli` on Windows, and the second wasn't tried.

## What the proof doesn't say

- **It doesn't say that the program is good.** It says from which source it was built. A fault in the source is in the file too.
- **The files aren't signed for Windows or macOS.** Both systems may still warn about them or block them. That needs a certificate, which Efe doesn't have.
- **It trusts GitHub and Sigstore.** If GitHub's machines or its service for identities were broken into, a wrong proof could look right.
- **It trusts the owner's account.** Whoever may push a tag can build a release, and it gets a right proof.
