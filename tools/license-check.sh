#!/bin/sh
set -eu

cargo deny check licenses
cd pgrx && cargo deny check licenses
