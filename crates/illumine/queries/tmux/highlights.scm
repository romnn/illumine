; Derived from the highlights of Freed-Wu/tree-sitter-tmux
; (https://github.com/Freed-Wu/tree-sitter-tmux), queries/highlights.scm of the tree-sitter-tmux
; crate 0.1.5, under the MIT License.
;
; Changed for illumine: the captures take Helix's names, the `@spell` helper and the import
; keyword of `source-file`, a keyword like any other command, are gone, a user option's `@` is
; matched with `#not-match?`, which tree-house knows, rather than Neovim's `#not-lua-match?`, a
; quoted string's quotes are part of the string, as in Helix's queries, and the condition of
; `if-shell -F` is a string.

(comment) @comment

[
  (string)
  "'"
  "\""
] @string

; The condition of `if-shell -F` is a format, which the injections leave to this string; its
; flags take their tone below.
((if_shell_directive
  (command_line_option) @_flags
  (shell) @string)
  (#match? @_flags "^-[A-Za-z]*F"))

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

(hook_name) @variable.other.member

"=" @operator

";" @punctuation.delimiter

[
  "{"
  "}"
  "["
  "]"
] @punctuation.bracket
