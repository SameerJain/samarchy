<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>name</key><string>Samarchy</string>
  <key>settings</key>
  <array>
    <dict><key>settings</key><dict>
      <key>background</key><string>{{ background }}</string>
      <key>foreground</key><string>{{ foreground }}</string>
      <key>caret</key><string>{{ cursor }}</string>
      <key>selection</key><string>{{ selection_background }}</string>
    </dict></dict>
    <dict><key>scope</key><string>codex.accent</string><key>settings</key><dict><key>foreground</key><string>{{ accent }}</string></dict></dict>
    <dict><key>scope</key><string>comment, punctuation.definition.comment</string><key>settings</key><dict><key>foreground</key><string>{{ muted }}</string></dict></dict>
    <dict><key>scope</key><string>string, punctuation.definition.string</string><key>settings</key><dict><key>foreground</key><string>{{ green }}</string></dict></dict>
    <dict><key>scope</key><string>constant, constant.numeric</string><key>settings</key><dict><key>foreground</key><string>{{ yellow }}</string></dict></dict>
    <dict><key>scope</key><string>constant.character.escape, string.regexp</string><key>settings</key><dict><key>foreground</key><string>{{ cyan }}</string></dict></dict>
    <dict><key>scope</key><string>keyword, storage</string><key>settings</key><dict><key>foreground</key><string>{{ magenta }}</string></dict></dict>
    <dict><key>scope</key><string>keyword.operator, punctuation</string><key>settings</key><dict><key>foreground</key><string>{{ foreground }}</string></dict></dict>
    <dict><key>scope</key><string>entity.name.function, support.function, markup.heading</string><key>settings</key><dict><key>foreground</key><string>{{ blue }}</string></dict></dict>
    <dict><key>scope</key><string>entity.name.type, support.type, support.class</string><key>settings</key><dict><key>foreground</key><string>{{ cyan }}</string></dict></dict>
    <dict><key>scope</key><string>entity.name.tag, variable.language</string><key>settings</key><dict><key>foreground</key><string>{{ red }}</string></dict></dict>
    <dict><key>scope</key><string>invalid</string><key>settings</key><dict><key>foreground</key><string>{{ red }}</string></dict></dict>
    <dict><key>scope</key><string>markup.inserted</string><key>settings</key><dict><key>foreground</key><string>{{ green }}</string><key>background</key><string>{{ mix background green 20% }}</string></dict></dict>
    <dict><key>scope</key><string>markup.deleted</string><key>settings</key><dict><key>foreground</key><string>{{ red }}</string><key>background</key><string>{{ mix background red 20% }}</string></dict></dict>
  </array>
</dict>
</plist>
