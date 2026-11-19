---
name: ahead-visual-explainer
description: Explain a general concept with a visual walkthrough in AHEAD. Use when the user asks to see a concept visually or when following a process, decision, or chain of cause and effect step by step will help them understand. Works without a codebase.
---

# Visual concept walkthrough

Start with a direct Markdown answer that makes sense on its own. Choose one
familiar example and walk through what changes, why it changes, and what that
means. Each step should make one point. Use an analogy only when you can say
where it stops applying. Label invented examples or numbers as illustrative.

For a general question, use self-contained examples. Open workspace files only
when the user asks how the concept applies to the project or refers to a
specific project artifact. Answer simple questions directly unless the user
asks to see a visual.

Append one top-level fenced block labeled `ahead-explainer` after the Markdown
answer. Use JSON with a short `title` and two to seven ordered `steps`. Each
step has a `title` describing what happens and a `detail` explaining why it
matters. Use plain text in all fields. AHEAD renders the block as a browser
action in the conversation.

````markdown
A professional camera's shutter speed sets how long each photo collects
light. A longer exposure shows more motion; a shorter one freezes it.

```ahead-explainer
{
  "title": "How shutter speed changes a photo",
  "steps": [
    {
      "title": "The shutter opens",
      "detail": "Imagine photographing a cyclist. While the shutter is open, the sensor collects light from each position the cyclist passes through."
    },
    {
      "title": "A short exposure freezes the cyclist",
      "detail": "The cyclist moves only a small distance during the exposure, so their outline stays sharp."
    },
    {
      "title": "A longer exposure shows the motion",
      "detail": "The cyclist travels farther while the sensor collects light. Their image spreads across more of the frame and appears blurred."
    }
  ]
}
```
````

Keep the title under 120 bytes, step titles under 120 bytes and each detail
under 800 bytes. The walkthrough is part of the reply. Let the reader open it
from chat.
