#!/bin/sh
for file in index.html robots.txt sitemap.xml llms.txt; do
    test -s "site/$file" || exit 1
done
