# Frame — состояние работы

Обновлено: 2026-12-06.

## Ветки и worktree

- `main` — последний merge: clangd completion (`7c0dee4`).
- Текущая ветка: `feature/find-replace` (не слита).
- Worktree: `C:\Users\Arnee\.local\share\opencode\worktree\e8b008\search-nav`.
- SDD-ledger: `.superpowers/sdd/2026-12-06-find-replace/progress.md` (git-ignored, но лежит в worktree).

## Сделано в feature/find-replace

- План: `docs/superpowers/plans/2026-12-06-find-replace.md`.
- `68d3724` — `feat(search): in-file find and replace`.
- `066628a` — `fix(search): keep find field focus during jumps`.
- `49afc80` — `fix(search): keep find focus in qml and xml editors`.
- Task 1 прошла review после двух fix-раундов: **clean**.
- `cargo test` — 46/46, `cargo build` — без предупреждений.
- Работает: `Ctrl+F`, поле «Найти», счётчик, `Enter`/`Shift+Enter`,
  замена текущего и «Все», подсветка совпадений, закрытие по `Esc`.
- Поиск регистрозависимый, литеральный (без regex), только по активному файлу.
- Скриншот открытой панели: `%TEMP%\opencode\frame\find-bar.png`.
- Автоматический ввод в поле `SendKeys` нестабилен; структурно фокус
  исправлен и покрыт re-review, но ручную проверку ввода стоит повторить.

## Что осталось по этой ветке

1. Task 2: обновить `README.md` и `docs/ROADMAP.md` (поиск/замена,
   ограничения, этап 5 частично), затем review.
2. Финальный whole-branch review `feature/find-replace`.
3. Merge в `main` (локально, как договаривались), удалить worktree/ветку.

## Следующие крупные блоки (после find-replace)

- Поиск по проекту (`Ctrl+Shift+F`) с асинхронным обходом файлов и
  результатами в панели.
- Быстрый переход к файлу (`Ctrl+P`) и символу (clangd
  `workspace/symbol`, `Ctrl+Shift+O`).
- Кликабельные ошибки сборки в консоли (qmake/make output → file:line).
- Затем: CMake-проекты, Git, переменные/watch в отладчике, мастер
  проектов, установщик.

## Как продолжить

```powershell
cd C:\Users\Arnee\.local\share\opencode\worktree\e8b008\search-nav
$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"
git status
cargo test
Get-Content .superpowers\sdd\2026-12-06-find-replace\progress.md
```

Продолжить с Task 2 (docs), затем финальный review и merge.
