# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users
The single primary user is the project owner: a developer who works with ZCode (an AI coding agent) every day. They keep the desktop whale running for the same-window todo list, and optionally install the AI collaboration review plugin for a quick daily glance; plugin windows open from the whale's right-click menu, independently of the pet.

## Product Purpose
桌面伙伴 is a transparent, always-on-top desktop pet (a blue whale) on Windows that hosts lightweight plugins through a signed official catalog and local zip installs. The official todo plugin feeds a same-window todo list from 群务台. The optional review plugin reads local ZCode session data read-only and tells the user how well they are working with AI: habit scores, trends, prompt quality, context and cost, rhythm, output, repeated prompts worth templating, quizzes, and a prompt template library. Success: the host stays small and generic, and the user can add or remove capabilities without reinstalling the pet.

## Positioning
A local, private plugin host that already lives on the desktop, not a cloud dashboard. The review plugin's analysis stays on the machine; its rules are adapted from Microsoft AI Engineering Coach (MIT).

## Operating Context
- Tauri 2 + React/TypeScript desktop app, Windows, WebView2. The pet is a 128×128 transparent window; plugin UIs run in independent webviews at `http://plugin.localhost/...`.
- Used in daytime, normal indoor office light.
- The review plugin's data scope switches between the last 7 and 30 days, all sessions / one project group / one conversation.
- Optional AI features call a separately configured OpenAI-compatible model; every send is previewed and confirmed first.

## Capabilities and Constraints
- Official review plugin (separate repository): tabs 概览, 提示词, 习惯诊断, 上下文与成本, 节奏, 产出, 技能发现, 学习, 模板库, plus 本对话 when one conversation is selected.
- Five habit groups with 0–100 scores: 提示词质量, 会话习惯, 代码把关, 工具与模型, 上下文管理; each finding has severity, metric, fix, threshold, evidence excerpts.
- Read-only: the review plugin never edits session data. Sub-agent sessions are excluded.
- The host contains no review, model-settings or template code; those live in the plugin package.

## Brand Commitments
- The desktop whale (`src/pet/sprites/whale.png`, sky blue with white belly, friendly) is the product's character. The review window should carry the whale's friendliness and approachability while remaining a serious working tool (user-confirmed 2026-11-19).
- UI language is Simplified Chinese; copy is plain and direct.

## Evidence on Hand
- Real local ZCode data on the owner's machine (e.g. 30 days: 116 conversations, 803 prompts). No testimonials, customers, or external claims exist; none may be invented.

## Product Principles
1. Glance first: overall score and trend lead; detail is one click away.
2. Tell the user what to fix next, not just what happened.
3. Private and local by default; anything sent to a model is shown first.
4. A companion, not a judge: findings are framed as coaching.
