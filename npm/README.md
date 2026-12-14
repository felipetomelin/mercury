# @felipetomelin/mercury

Prebuilt [Mercury](https://github.com/felipetomelin/mercury) binaries for npm.

    npm install -g @felipetomelin/mercury

The right binary comes from an optional per-platform package
(`@felipetomelin/mercury-<os>-<arch>`: darwin-arm64, darwin-x64, linux-x64,
linux-arm64). Windows is not published for now. There is no postinstall script. Do not install with
`--omit=optional`. npm installs do not self-update: use
`npm update -g @felipetomelin/mercury`.
