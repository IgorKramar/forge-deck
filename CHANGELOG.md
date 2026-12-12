# Changelog / История изменений

## 0.5.0 — Unreleased / В разработке

- Select a diff line, comment, reply and review a specific revision. GitHub supports three review decisions. GitLab approval depends on the server's permission response. Both merge flows send the expected SHA.
- Recover local drafts, edit with F3, check a missing acknowledgement with F6. Known stale positions and uncertain writes stay locked.
- Добавлены комментарии к строкам, ответы в обсуждениях и одобрение изменений. В GitHub можно запросить исправления или оставить отзыв без решения. При слиянии на обеих платформах передаётся ожидаемый SHA.
- Черновики сохраняются между запусками. F3 открывает редактор, F6 сверяет неизвестный результат без повторной отправки. [Условия и ограничения](docs/releases/v0.5.0.md).

## 0.4.0 — Development baseline / Предыдущая сборка

- Search commands and recent projects with `w`, read assigned issues and inbox items, inspect commits and release notes.
- Compare numbered hunks side by side, read inline feedback and draft a general comment. F2 checks the destination, F4 confirms publication. One draft lives in memory.
- Use `--read-only`, `--doctor --json` and four palettes. Ignore late replies and clear obsolete pages. [Scope and checks](docs/releases/v0.4.0.md).
- Клавиша `w` открывает поиск команд и недавних проектов. Добавлены задачи, входящие, история коммитов и описания релизов.
- Появились сравнение в двух столбцах, номера строк, комментарии к коду и редактор общего комментария. F2 проверяет адресата, F4 подтверждает публикацию. Один черновик хранится в памяти.
- Добавлены режим чтения, диагностика в JSON и четыре палитры. Старые ответы и строки с предыдущей страницы больше не подменяют данные.

## 0.3.0 — 2026-10-28

### English

- GitLab Deck becomes **Forge Deck**, a terminal workspace for GitHub and GitLab.
- GitHub repositories, organizations, involved PRs, code, branches, diffs, general PR comments, Actions runs, jobs, and logs.
- Confirmed GitHub CI rerun/cancel actions and eight administrator-only repository settings.
- Existing GitLab project, group, MR, pipeline, job, log, and project-settings workflows.
- Platform switching, server-scoped favorites, GitHub Enterprise and self-managed GitLab support.
- English and Russian UI, language switching, and migration from GitLab Deck preferences; the `gitlab-deck` command remains compatible.
- MIT license and first official binary release, with native Linux x86_64/ARM64 CI, archive smoke checks, build information, and SHA256 checksums.

### Русский

- GitLab Deck переименован в **Forge Deck** — терминальное пространство для GitHub и GitLab.
- Репозитории и организации GitHub, PR с вашим участием, код, ветки, диффы, общие комментарии PR, Actions, джобы и логи.
- Повтор и отмена CI GitHub с подтверждением, восемь настроек репозитория для администратора.
- Сохранены сценарии GitLab: проекты, группы, MR, пайплайны, джобы, логи и настройки проекта.
- Переключение платформ, избранное с привязкой к серверу, поддержка GitHub Enterprise и собственных серверов GitLab.
- Интерфейс EN/RU, переключение языка и перенос настроек GitLab Deck; команда `gitlab-deck` продолжает работать.
- MIT и первый официальный бинарный релиз: нативный CI Linux x86_64/ARM64, проверки архивов, сведения о сборке и SHA256.

Comments are read-only; PR/MR merging and instance administration are not included. See the README for platform-specific limits.
Комментарии доступны только для чтения; слияния PR/MR и администрирования инстанса нет. Ограничения платформ описаны в README.
