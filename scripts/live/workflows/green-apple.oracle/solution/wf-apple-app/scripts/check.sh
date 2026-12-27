#!/bin/sh
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
exec xcodebuild test -quiet -project TinyTimer.xcodeproj -scheme TinyTimer -derivedDataPath .build \
    -destination "platform=iOS Simulator,name=iPhone 17 Pro"
