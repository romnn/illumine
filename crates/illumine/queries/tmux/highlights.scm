; Derived from the highlights of Freed-Wu/tree-sitter-tmux
; (https://github.com/Freed-Wu/tree-sitter-tmux), queries/highlights.scm at commit
; aefc10952f29591208623f8c5e28885fcdbc1379, under the MIT License.
;
; Changed for illumine: the captures take Helix's names, the `@spell` helper is gone, a user
; option's `@` is matched with `#not-match?`, which tree-house knows, rather than Neovim's
; `#not-lua-match?`, and a quoted string's quotes are part of the string, as in Helix's queries.

(comment) @comment

[
  (string)
  "'"
  "\""
] @string

(path) @string.special.path

(int) @constant.numeric.integer

[
  (option)
  (name)
] @variable

(command_line_option) @variable.builtin

((option) @variable.builtin
  (#not-match? @variable.builtin "^@"))

[
  (if_keyword)
  (elif_keyword)
  (else_keyword)
  (endif_keyword)
] @keyword.control.conditional

[
  (hidden_keyword)
  (command)
] @keyword

(source_file_directive
  (command) @keyword.control.import)

(hook_name) @variable.other.member

"=" @operator

";" @punctuation.delimiter

[
  "{"
  "}"
  "["
  "]"
] @punctuation.bracket
