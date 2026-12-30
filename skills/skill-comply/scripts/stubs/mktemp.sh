#!/bin/sh
case " $* " in
  *" -t "* | *" -dt "*) exec /usr/bin/mktemp -p "$TMPDIR" "$@" ;;
  *XXX*) exec /usr/bin/mktemp "$@" ;;
  *) exec /usr/bin/mktemp -p "$TMPDIR" "$@" ;;
esac
