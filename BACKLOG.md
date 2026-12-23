# Backlog

Candidates not picked yet. Once one is picked, it moves to `TODO.md`.

## Drop Magisk from the download

The Google Play image is a `user` build, so MTPlayer can't use Magisk's `resetprop` on
it. `mtp sdk install` still downloads it and asks for its GPL-3.0 text. Removing it
changes the manifest schema, the installer and their tests.
