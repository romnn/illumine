; The injections of Freed-Wu/tree-sitter-tmux (https://github.com/Freed-Wu/tree-sitter-tmux),
; queries/injections.scm at commit aefc10952f29591208623f8c5e28885fcdbc1379, unchanged, under the
; MIT License.
;
; illumine has no `comment` or `tmuxf` grammar, so comments and formats keep their own highlights,
; and only the shell commands take Bash.

((shell) @injection.content
  (#set! injection.language "bash"))

(comment
  (body) @injection.content
  (#set! injection.language "comment"))

(set_option_directive
  (command)
  (option) @_option
  (value
    content: (string) @injection.content)
  (#any-of? @_option
    "set-titles-string" "window-status-format" "window-status-current-format" "status-left"
    "status-right")
  (#set! injection.language "tmuxf"))

(inputs
  content: (string) @injection.content
  (#set! injection.language "tmuxf"))

(if_statement
  (if_keyword)
  (condition
    (string) @injection.content)
  (#set! injection.language "tmuxf"))

(if_statement
  (elif_keyword)
  (condition
    (string) @injection.content)
  (#set! injection.language "tmuxf"))
