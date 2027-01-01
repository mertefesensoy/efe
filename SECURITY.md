# Security

Efe is a preview. Only the [newest release](https://github.com/mertefesensoy/efe/releases/latest) gets security fixes, and a fix comes as a
new release. There is no promise on how long that takes.

## Report a vulnerability

Please don't open a public issue for it.

1. **On GitHub, in private.** Open the repository's [Security tab](https://github.com/mertefesensoy/efe/security) and choose
   "Report a vulnerability".
2. **By email,** if you can't use GitHub: [sensoymertefe@gmail.com](mailto:sensoymertefe@gmail.com).

Say which version or commit you used, on which system, and how to see the problem. A small `.efe` program that shows it
helps most.

## What to expect from Efe

`efe run` runs a program with your own rights, and there is no sandbox. So run only programs that you trust, as with any
other language.

[The threat model](docs/security/threat-model.md) says what protects you today and what doesn't.
[Check a downloaded file](docs/security/check-a-download.md) shows how to see which workflow and commit made a release.
Files that an older workflow made, like those of 0.1.0, have checksums only.
