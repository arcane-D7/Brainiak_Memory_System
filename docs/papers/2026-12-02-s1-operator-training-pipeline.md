---
title: "Opening the S1 Operator"
subtitle: "A reproducible training pipeline for small decision models, and why it belongs in the open-source repo"
date: 2026-12-02
author: Marcos Freitas
tags: [S1, training, evaluation, open-source, local-first]
description: "The pipeline behind Brainiak's small decision model, the numbers we can defend, and the recommendation to publish the recipe in the open-source host repository."
---

# Opening the S1 Operator

### A reproducible training pipeline for small decision models, and why it belongs in the open-source repo

**Marcos Freitas** · 2 December 2026 · 14 min read

> **Summary.** Brainiak's S1 operator is a small, non-generative model that decides what an agent should do next: whether it needs tools, which tool domain, how much thinking effort, whether it needs memory, and how sensitive the data is. This paper documents the pipeline behind it, the numbers we can defend, the numbers we cannot, and the recommendation that follows: publish the pipeline in the open-source host repository, keep the raw data and credentials private, and let other people reproduce the work. A private demo shows that something runs. A public pipeline shows why it should be trusted.

## 1. The decision layer is not a chatbot

Brainiak is a local-first memory and decision layer for coding agents. It stores facts and episodes, retrieves context, exposes MCP tools, and decides when a model should call a tool, consult memory, or slow down and think. Most of that decision work does not need a generative model. It needs a small classifier with a fixed set of answers, running on the same machine as the agent, at a latency and cost that make it invisible.

The S1 operator is that classifier. It is a six-layer ModernBERT-base encoder with five heads, roughly 70 million parameters, trained at a 256-token context. It does not write prose. It does not choose among 255 tools. It answers five bounded questions, and the rest of the system turns those answers into policy.

The constraint that shaped the design is simple: the runtime classifies fixed label sets with an argmax. There is no scoring head and no open-vocabulary choice. A model that must pick one of 255 tools cannot be served by this runtime; a model that picks one of eight tool domains can. That is why the operator predicts a domain and hands the shortlist to Kandor, the deterministic registry that chooses the concrete tool with its schema and policy. The operator decides where to look; Kandor decides what to call.

## 2. Five heads, one encoder

The operator has five heads, each with a closed label set:

| Head | Labels | What it feeds |
|---|---|---|
| `needs_tools` | yes, no | The entry gate for the tool path |
| `tool_domain` | web, filesystem, terminal, database, code, communication, media, system | The domain shortlist for the Kandor registry |
| `thinking_effort` | low, medium, high | The reasoning budget for the next step |
| `needs_memory` | yes, no | Whether the case-memory lookup is worth doing |
| `privacy_level` | public, internal, sensitive, secret | The policy gate for data handling |

Two other decisions that appeared in the original S1 design were deliberately removed. `model_tier` is a serving decision, not an operator decision. `context_profile` is a system preset. `retrieval_mode` has six values without reliable ground truth, and the retrieval policy already handles it. Keeping them would have added labels without adding signal. The operator keeps the five decisions that are uncertain, bounded, and useful to the runtime.

The architecture is intentionally boring: a ModernBERT-base trunk, six layers, 768 hidden dimensions, twelve attention heads, 1,152 intermediate dimensions, and five linear heads. The training context is 256 tokens, which is enough for the decision state and cheap enough to run on CPU. The deployment target is ONNX INT8 through tract. The export path is the next engineering step; this paper is about the training and evaluation pipeline that precedes it.

## 3. The pipeline

The pipeline has six stages. Each stage exists because the previous one produced a number we could not trust.

### 3.1 State collection

A training row is a compact description of a decision point: the user request, the workspace, the available tool catalog, the context budget, and the recent conversation. We do not train on raw sessions. We train on states that are small enough to label consistently and rich enough to support the five decisions. The state format is the part of the pipeline that transfers best to other agents, because it is independent of any particular model vendor.

### 3.2 Label generation with a teacher panel

The first datasets were labeled by a panel of three teacher models: deepseek-v4.1-flash-1017, glm-5.3, and qwen4-max. The panel votes on each head under a written rubric. The rubric matters more than the model names: it defines what counts as a tool need, how the eight domains are separated, when thinking effort should rise, and which data is sensitive. Rubric v2 is the current version, and every label in the v2 dataset was produced against it.

The panel is not ground truth. It is a reproducible reference. The first training report said this explicitly: a macro-F1 of 0.64 against the teachers means the student reproduces the teacher two thirds of the time, not that it makes the right decision two thirds of the time. We keep that distinction in every table below.

### 3.3 Gold and arbitration

To get closer to truth, we generated a 300-case gold set with `gpt-6.2-astra` through a subscription-backed `codex` run. The run completed with zero parse errors; 270 of the 300 cases were unanimous across the five heads. On the full set, `gpt-6.2-astra` agreed with the three-model panel 90.0% overall and 88.3% on `tool_domain`. On cases where the panel was unanimous, the agreement rose to 96.5%. It was approved as a fourth panelist and tiebreaker, with weight one, because the subscription makes re-runs cheap and the tiebreak only matters when the panel is split.

This is still LLM-adjudicated gold, not human gold. The 300 cases are a better reference than the panel alone, but they are not a substitute for human review. The next step is a small human adjudication set, starting with the 268 disagreements already queued in the lab.

### 3.4 Datasets

Three dataset versions matter for this paper:

| Dataset | Rows | Composition | Heads with labels |
|---|---:|---|---|
| `s1-operator-v2` | 700 | Session states labeled by the teacher panel under rubric v2 | All five |
| `s1-operator-v4` | 1,699 | 700 v2 rows plus 999 external function-calling rows | All five on v2; only `needs_tools` and `tool_domain` on the external rows |
| `s1-operator-v9` | 2,802 | The current expanded set, including the gold and external rows | All five where available |

The external rows are the important addition and the important caveat. They come from public function-calling datasets, and their `needs_tools` and `tool_domain` labels are derived by rule rather than by the panel. That makes them useful for the two heads that need volume, and useless for the other three. The v4 report is explicit: the external data moved the two weak heads and nothing else.

### 3.5 Training

Training is a five-fold stratified run over the chosen dataset, with two epochs per fold on CPU. The v2 k-fold run took 221 seconds of wall time. The script is `lab/training/brainiak-s1-operator/train.py`; the heads are class-weighted; the seed is fixed in both the k-fold and single-split paths. The checkpoint is a real artifact with the five heads in the runtime layout `[8, 3, 1, 1, 4]`, and it loads with `strict=True`.

The single most useful fix in the pipeline was not a model change. It was the seed. `seed_everything()` existed from the start but was only called in the k-fold path, so every single-split run started from a different random initialization. That explains part of the eight-point spread that motivated the k-fold investigation. The numbers before the fix are not comparable with the numbers after it, and we say so instead of hiding the seam.

### 3.6 Evaluation and the fixed anchor

Evaluation reports the mean and standard deviation of five folds. A single split is a sample of one fold, and we no longer report one. For `privacy_level`, a fold without a class is reported as not evaluated, not as a silent zero.

The v4 result exposed a methodological gap: the v4 validation set includes external English rows that the v2 validation set did not, so a v2-to-v4 comparison mixes more data with a different evaluation distribution. The fix is a fixed `--eval-data` anchor. The anchor is `lab/evals/s1-operator-anchor-v1.jsonl`, 140 rows, and it is mandatory for every future comparison. Without it, each dataset change moves the target and no number is comparable with the previous one.

## 4. The numbers we can defend

The v2 k-fold is the honest baseline. It is the same 700 rows, the same five heads, and the same five folds for every run:

| Head | Metric | Mean (5 folds) | Std | Min | Max |
|---|---|---:|---:|---:|---:|
| `needs_tools` | F1 (yes) | 0.8110 | 0.0243 | 0.7784 | 0.8387 |
| `tool_domain` | macro-F1 (8 classes) | 0.4895 | 0.0547 | 0.4385 | 0.5773 |
| `thinking_effort` | macro-F1 (3 levels) | 0.6244 | 0.0327 | 0.5679 | 0.6501 |
| `needs_memory` | F1 (yes) | 0.5008 | 0.0242 | 0.4783 | 0.5357 |
| `privacy_level` | macro-F1 (4 classes) | 0.4697 | 0.0917 | 0.3916 | 0.5858 |

The v4 run adds 999 external rows:

| Head | v2 alone | v4 with external | Change |
|---|---:|---:|---:|
| `needs_tools` | 0.8110 ± 0.024 | 0.8795 ± 0.012 | +6.9 pp |
| `tool_domain` | 0.4895 ± 0.055 | 0.5545 ± 0.037 | +6.5 pp |
| `thinking_effort` | 0.6244 ± 0.033 | 0.6009 ± 0.019 | -2.4 pp |
| `needs_memory` | 0.5008 ± 0.024 | 0.4642 ± 0.136 | -3.7 pp |
| `privacy_level` | 0.4697 ± 0.092 | 0.6058 ± 0.138 | +13.6 pp |

The two gains on `needs_tools` and `tool_domain` are larger than their standard deviations. The `tool_domain` gain is especially useful because the deviation fell from 0.055 to 0.037: more data made the head both better and more stable. The other three rows are not evidence of improvement. The external rows do not carry those labels, so the v4 numbers for them are the same 469 v2 rows split differently. The `privacy_level` gain of 13.6 points has a standard deviation of 0.138 and two folds without a `sensitive` class; it is fold composition, not learning. The `needs_memory` deviation of 0.136 says there is no signal. The `thinking_effort` change is inside the noise.

The v4 numbers are directionally useful and not a clean ablation. They answer "what happens when we add external data to the mixture?" They do not answer "how much better is the model on the same target?" The fixed anchor is how the next paper answers that.

## 5. The number we cannot defend

The first operator training run reported `tool_domain` macro-F1 0.6408 on a 140-row validation split. The five-fold mean is 0.4895. The single split was 15 points above the mean because it was a lucky sample, and the run also started from an unseeded initialization. The corrected number is the one in the table above.

That correction is the most important result in the project. It changed how we report everything. A single split is now a bug, not a result. A comparison without the fixed anchor is now a hypothesis, not a measurement. The seed, the folds, and the anchor are part of the pipeline in the same way the model is.

The same lesson applies to the teacher comparison. A run on a T4 GPU produced `tool_domain` 0.5657, which looked worse than the XPU run. Once the five folds were measured, 0.5657 was inside the fold distribution. The GPU was not worse. The sample was different. The pipeline now says that out loud.

## 6. What the model is for, and what it is not

The operator is useful today for `needs_tools`. A 0.81 F1 on the yes class is enough to gate the tool path behind a cheap local decision, with the system free to fall back when confidence is low. The model is not useful yet as an autonomous router. `tool_domain` at 0.55 is above the 0.125 chance level for eight classes, so it has learned something, but it is halfway to a decision that a registry can rely on without a fallback.

The other three heads are not evaluable at the current data volume. `privacy_level` has four `secret` examples and fifteen `sensitive` examples in the v2 set; a five-fold split cannot stratify them reliably. `needs_memory` has a standard deviation as large as its mean in v4. `thinking_effort` is stable but flat. The next improvements are data improvements, not architecture improvements. That is the honest conclusion of the pipeline, and it is the reason the pipeline is worth publishing.

## 7. The recommendation: open the pipeline, keep the data private

The open-source host repository, `Brainiak_Memory_System`, is public under Apache-2.0. The training work lives in a private lab. That split made sense while the pipeline was being discovered. It no longer does. The pipeline is now stable enough to be reviewed, and the visibility argument is stronger than the secrecy argument.

The recommendation is not "publish everything." It is "publish the recipe, the measurements, and the artifacts that make the measurements reproducible." The raw sessions, the teacher credentials, and the household data stay private. The code and the evaluation surface become public.

| Artifact | Publish | Why |
|---|---|---|
| Training script (`train.py`) | Yes | A reader can rerun the five folds |
| Dataset schema and manifests | Yes | External teams can adapt their own states |
| Evaluation harness and the 140-row anchor | Yes | Numbers become comparable across papers |
| Sanitized training reports | Yes | The negative results are the useful part |
| Model card and ONNX/INT8 release | Yes | Local deployment without a cloud dependency |
| Raw sessions and household data | No | Privacy and consent |
| Teacher API keys and provider credentials | No | Security |
| Human gold with personal data | No | Privacy and consent |
| Official plugin internals | No | Third-party trust boundaries |

The public artifact should live next to the host code, not in a separate marketing repository. A reader who clones the repo should find the training recipe, the anchor, and the report that explains the numbers. The landing page can style the paper, but the repo is the source of truth. That is the difference between a demo and a pipeline.

The visibility case is simple. A public pipeline lets a reader check the claim, reproduce the k-fold, and submit a better dataset. It also makes the repository useful to people who will never install the app. A private demo shows that something runs; a public pipeline shows why it should be trusted. The cost is small because the code is already modular, and the risk is manageable because the sensitive parts are data and keys, not the training loop.

The main risk is overclaiming. `tool_domain` at 0.55 is not a router. `privacy_level` is not evaluable at four `secret` examples. The paper says so in every table, and the repo should say so in the model card. Publishing the negative results is part of the recommendation, not an apology for it.

## 8. What comes next

The next measurement uses the 140-row anchor and the v9 dataset. The v9 set has 2,802 rows; the anchor makes the next number comparable with the v2 and v4 numbers even though the training mixture changes. The next training run is a measurement, not a launch.

The gold work continues with the 268 disagreements already queued for arbitration. The 300-case `gpt-6.2-astra` set is complete; the human review is the missing layer. A small human set is worth more than another thousand teacher labels for the three heads that are currently flat.

The memory judge is the next model surface: a separate head set for deciding whether a retrieved case is relevant, not just whether memory is needed. The first training report for the memory judge exists; it is the next paper in this log.

The export path is the engineering step that turns the checkpoint into a product: ONNX export, INT8 quantization, a `tract` backend, a real tokenizer, and a release manifest with hashes. The runtime trait and the manifest validation already exist. The backend is the missing piece.

The final step is a shadow A/B in the real agent loop: the operator's decisions run beside the current policy, without changing behavior, and the disagreement rate is reviewed before any decision is delegated to the model. That is how a 0.55 head becomes a product decision rather than a benchmark number.

## 9. Reproduce this

The public repository is [arcane-D7/Brainiak_Memory_System](https://github.com/arcane-D7/Brainiak_Memory_System). This paper lives in `docs/papers/2026-12-02-s1-operator-training-pipeline.md`.

The v2 k-fold command:

```sh
.venv-ml/Scripts/python.exe lab/training/brainiak-s1-operator/train.py \
  --data lab/datasets/s1-operator-v2.jsonl --folds 5 --device cpu --epochs 2 \
  --out-dir .brainiak-lab/runs/s1-operator-v2-kfold
```

The v4 mixture and run:

```sh
.venv-ml/Scripts/python.exe tools/dataset/s1-operator/merge_datasets.py \
  --in lab/datasets/s1-operator-v2.jsonl --in lab/datasets/s1-operator-ext-fc.jsonl \
  --cap 300 --out lab/datasets/s1-operator-v4.jsonl \
  --manifest lab/datasets/s1-operator-v4.manifest.json

.venv-ml/Scripts/python.exe lab/training/brainiak-s1-operator/train.py \
  --data lab/datasets/s1-operator-v4.jsonl --folds 5 --device cpu --epochs 2 \
  --out-dir .brainiak-lab/runs/s1-operator-v4-ext
```

The raw datasets and the teacher credentials are private. The schema, the anchor, the harness, and the reports are the public surface. If you want to reproduce the v2 table exactly, you need the v2 rows; if you want to reproduce the method, the schema and the anchor are enough to build your own.

## 10. References

- Internal reports: `2026-11-17-s1-training-gap.md`, `2026-11-17-s1-operator-variant.md`, `2026-11-18-s1-operator-first-training.md`, `2026-11-19-s1-operator-kfold.md`, `2026-11-19-s1-operator-v4-external.md`, `2026-11-28-gpt62-gold.md`.
- Warner et al., "ModernBERT: A Modern Bidirectional Encoder for Fast, Memory Efficient, and Long Context Finetuning and Inference," arXiv:2412.13663, 2024.
- ONNX Runtime documentation, https://onnxruntime.ai.
- tract, https://github.com/sonos/tract.
- The public host repository, https://github.com/arcane-D7/Brainiak_Memory_System.

---

*Marcos Freitas builds local-first developer tools at Arcane-D7 and maintains Brainiak. This is the first paper in the Brainiak research log. The next one covers the memory judge.*