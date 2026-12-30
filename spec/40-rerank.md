# 40 — The reranker: the first results, read again with the question

Author: Harvey Rayhanson (Rayhanson-Git). Normative. Acceptance: `acceptance/rerank.yaml` (RR cases). Code:
`src/rerank.rs`, `src/helper.rs`, `src/search.rs`. Switches: `rerank` (`off`, `on`; off by default in both modes),
`rerank_model`, `rerank_model_sha256` (22 §1).

Search ranks by words, by meaning and by passages, each apart from the others. A reranker is a small model that
reads the question and one result together and says how well they fit. It runs on this machine, in a server of its
own, and it only changes the order of the first results: it adds none and drops none.

## 1. When it runs

Only in `search_brain`, only with `rerank` on, and only when the passage lane was used (22 §2). Every other search
(the similar notes of a write, the context bundle, the self-test) is as without it. With fewer than two results that
may move (§2) nothing is asked.

## 2. What it reads

The first 8 results of the fused list (04 §7, with documents and pictures placed), before the limit cuts it. For
each: a line with the title (the file's name; of a note without `.md`), then `[{date}] ` when there is a date, then
the first 600 characters of one passage (18 §4):

1. the passage of the result's first anchor;
2. for a result without an anchor, or whose anchor is no passage: the passage that holds the most different words of
   the question (words of three letters or more, letter case ignored), the first of equals;
3. for a document (32), the text the night stored for its first anchor.

A conversation with a transcript (36 §2) has the transcript's passages as well as its own: at an anchor that both hold,
what was heard is read, because the chat has only the clip's link there. Its title stays the conversation's.

The date is the passage's own, else the note's (20 §2), at most its first 10 characters (`2026-03` stays as it is). An archived exchange (29 §1) is never
read. The question is cut at 600 characters.

A result found through a picture (33 §5), and one with no such text, **keeps its place** and is not read. The others
move only among their own places. Documents and pictures count among the 8, so with `rerank` on a document can change
which notes are read; the rules that they move no note (32 §6 step 3, 33 §5 step 4) are about the list before this step.

## 3. The order

With *t* the result's place among those that move (from 0) and *m* its place by the model's score, results stand by
`1/(5 + t) + 1/(5 + m)`, the highest first, equal ones as before. The model alone does not decide: today's order has
half the say. These numbers were chosen on one set of real questions and tested once on another; a change of any of
them needs a new test.

## 4. The server

The same `llama-server` program as the embedding helper's (19 §3), started with `--rerank` and the file that
`rerank_model` names, checked against `rerank_model_sha256` first. It lives in the folder `rerank` of the state folder,
with its own `helper.lock`, `helper.start.lock` and `helper.log`, under the rules of 19 §3.2 and 22 §3: attached first,
started in the background when `query_server` is on, never two starts, none while the night holds `embed.lock`, a
failed start not repeated for 10 minutes. A search whose passage lane is on begins that start before its own lanes run,
so that a cold start loads both models at once. It has four places of 2,048 tokens: a text of 600 characters and a usual
question fit, in any script. It unloads the model after the idle seconds of 19 §3.1.

A running server whose lock names another model than the settings (another file or pin, 19 §3.1) is never asked: with
`query_server` on it is replaced by the right one, else the reason is `the running reranker has another model`. The
embedding server needs no such rule: its vectors name their model, and scores do not.

stop_leftover (19 §3.4) stops this server too, so `enigma-night stop`, the night's end and its guard leave neither
running. For 36 §5.1 it counts as a running model server.
**Known limit.** A stop that lands while a search is still loading this server, or the embedding server, can be followed
by one more start of it (19 §3.2 step 3 takes the end for a lost port). It then unloads after its idle seconds, and the
next stop ends it.

## 5. When it fails

A search waits for it for 2 seconds at most. Without an answer in time, or with one that has not one finite score for
every text, the list stays as it was and the result carries the notice `the reranker was not used: {reason}`.

It is made for a graphics chip. On a machine where the server runs on the processor alone it may never answer in time:
leave `rerank` off there.
