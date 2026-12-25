# ADR-015: How authoring turns a company's documents into rules, and what it plugs in

- **Status:** proposed
- **Date:** 2026-12-25
- **Story:** DNK-120
- **Amends:** ADR-013 (the drafting loop), with DNK-109 to DNK-114

## Context

Drafting rules from a company's own procedures is the part of Donka a buyer sees first: rules can
be written by hand, but the assistant saves the weeks it takes to read a procedure manual and turn
it into decisions. The owner asked on 25 December 2026 that this path be as good as it can be, and
that the tools other projects built for it be weighed before anything more is written by hand,
young projects and projects from China and Japan included.

What authoring does today (ADR-013, DNK-110 to DNK-114):

1. The library reads PDF, DOCX, Markdown and text into numbered sections (`split.rs`).
2. One request sends the editor's ask with up to 60,000 characters of sections, and the model
   answers one proposal: the whole JDM graph with its input contract, scenarios, the changes with
   the section each comes from, and questions where the documents are silent or disagree.
3. Studio checks it (graph schema, engine, contract, every scenario run in the engine) and sends
   failures back, `DONKA_AUTHORING_ATTEMPTS` times at most. An editor accepts it in part.
4. The conversation explains a decision with sources and turns a change into a proposal.
5. `donka-admin authoring-eval` measures four fictional policies per model; results are being
   published (DNK-113, donka#233).

This is sound at its core: a model never edits anything, every proposal is checked by the engine,
cites its sources and waits for a person. No framework does that part for us. Its limits are in
what the model is given and how much it is asked at once.

## The limits, from the largest

1. **Scanned documents are refused.** A PDF without a text layer is turned away rather than read
   wrong, and images are not read. Many procedures in banks and microfinance lenders exist only as
   scans, with stamps and signatures.
2. **Tables lose their shape.** PDF text comes out line by line (`pdf-extract`); a grid of
   thresholds by product and tenor reaches the model as a run of numbers. Credit policies keep
   their rules in exactly these tables.
3. **Long manuals are cut.** Sections past 60,000 characters (about 25 pages) are left out of the
   request, and said to be. A 100-page manual loses three quarters of its rules.
4. **One request does everything.** Finding the data a decision needs, the rules, their order and
   the scenarios, for the whole decision at once, is the hardest form of the task. The research
   below shows where accuracy is lost.
5. **One decision per ask.** Nothing reads a set of procedures and says which decisions they hold
   (eligibility, limits, pricing, approval levels) or where two documents disagree.
6. **No measure of coverage.** An editor cannot see which sections became rules and which did not.

## What the research says

- **Giving the model the inputs first is the largest single gain.** Converting Dutch planning law
  into DMN decision models with GPT-5.1, supplying the input and output specification raised
  structural similarity by 37% and 54% (two model types); outcome equivalence on executed cases
  stayed near 51–53% overall, and a model can look right and decide wrong (0.85 similarity, 30%
  equivalent). Executing generated models on test cases is the only reliable check
  ([Graus et al., 2026](https://graus.nu/blog/wp-content/papercite-data/pdf/graus2026legaltext.pdf)).
- **Extract rules first, then their dependencies.** On 409 business documents (BREX, 2,855
  annotated rules), extracting condition-action rules reaches about 0.88–0.93 F1, while
  reconstructing how rules depend on each other reaches only 0.43–0.76; pseudo-code grounding
  extracts best, and reasoning models help most on conditional and parallel dependencies
  ([ExIde, arXiv 2505.18542](https://arxiv.org/html/2505.18542v3)).
- **Document reading has moved to small vision models.** On OmniDocBench v1.6, PaddleOCR-VL 1.6
  (Baidu, Apache-2.0, 0.9B) scores 96.3 and MinerU 2.5 Pro (OpenDataLab, Shanghai) 95.8; both read
  tables and run on a GPU, MinerU also on CPU. Scores fall by about 20 points on photographed pages
  ([summary of published benchmarks](https://www.docsumo.com/blog/best-ocr-models)).

So the order of work matters more than any framework: read the documents well, agree the data,
extract rules section by section with sources, then assemble and test each decision.

## The pipeline this ADR proposes

Each stage is checkable and leaves something an editor can correct before the next:

1. **Read.** Documents become Markdown with headings, tables kept as tables, page numbers, and an
   OCR confidence per page. The built-in Rust reader stays the default; an optional reader service
   handles scans and tables (see Docling below).
2. **Inventory.** Each section is sent alone (so a small local model keeps it in context, and a
   manual of any length is read whole), and returns the rules it states as condition, action and
   source, plus the data each rule uses. Sections with no rule are recorded as such.
3. **Data dictionary.** The data across all rules is merged into one list (name, type, unit,
   allowed values, the sections that use it). An editor confirms or edits it; it becomes the input
   contract. This is the research's largest gain, done with Donka's own contract (DNK-37).
4. **Decisions.** The rules are grouped into decisions (eligibility, limit, pricing, approval
   level); conflicts between documents and gaps are listed, with the table checks Donka already
   has (DNK-76).
5. **Draft.** Each decision is drafted against the confirmed contract from its rules only, with
   scenarios built from each rule's boundaries. Studio runs them in the engine as today; when the
   model allows it, three drafts are made and the one that passes the most scenarios is kept.
6. **Coverage.** A report shows which sections became which rules, which sections gave none and
   which questions are open; the editor accepts decisions in part in the playground (DNK-114).
7. **Measure.** The evaluation set adds scanned procedures, long manuals and documents with
   instructions hidden in them, and scores rules found, data agreed, scenarios passed and
   coverage, per model (DNK-113).

## The tools weighed

| Need | Tool | Verdict |
|---|---|---|
| Read scans and tables | **Docling** (IBM, MIT): layout model, TableFormer, OCR; `docling-serve` HTTP API in one container, CPU or GPU | **Adopt as an optional service.** The best fit for CPU servers in a bank, French included through its OCR engines. |
| | **docling-rs** (Rust port in the Docling organisation, MIT): same models in ONNX, `docling-rs-serve` image, about 0.37 GB of memory against 2.4 GB | **Watch.** Fast and light, and Rust like Studio, but young (about 100 stars, its own benchmarks); a candidate to embed later. |
| | **PaddleOCR-VL 1.6** (Baidu, Apache-2.0), **MinerU 2.5** (OpenDataLab, its own licence based on Apache-2.0, paid above large thresholds) | **Offer behind the same interface** when the bank has a GPU: they lead the benchmarks on tables. |
| | A vision model on the endpoint already configured (Qwen3-VL through Ollama, or a paid API) | **Offer as the no-new-service option**: pages sent as images to the model the bank already plugged in. |
| | Kreuzberg (MIT, Rust core) | Not adopted: Tesseract only, v4 in long-term support while v5 moves to another project. |
| Stream answers | **AI SDK UI** (Vercel, Apache-2.0) with shadcn/ui's chat components (June 2026: MessageScroller, Message, Bubble, Attachment, Marker, shimmer) and `@shadcn/helpers` to test streams without a model | **Adopt** (owner's agreement, 25 December 2026). TanStack AI (AG-UI protocol) is the alternative if the web app moves its AI state to TanStack; the Rust endpoint would change only its event format. |
| See every model call | **Langfuse** (MIT core, acquired by ClickHouse in 2026; PostgreSQL, ClickHouse, Redis and object storage) | **Not bundled.** Too heavy to ship in every bank, and not needed to be right. |
| | **OpenTelemetry GenAI spans** from Studio, which already exports OpenTelemetry | **Adopt**: one span per model call (model, tokens, time, outcome, never the text by default), readable by Langfuse, Arize Phoenix, OpenObserve or SigNoz, whichever the bank runs. |
| Several models behind one access | LiteLLM (MIT, Python) | **Not recommended**: its release pipeline was compromised in March 2026 and published a credential stealer. |
| | Bifrost (Go, Apache-2.0) | **Document as optional** for a bank that wants budgets and failover across providers; it speaks the OpenAI-compatible protocol Studio already uses. |
| | TensorZero (Rust, Apache-2.0) | Not adopted: its repository was archived in June 2026. |
| | A second endpoint in Studio's own settings | **Adopt** when a customer asks: failover to another model is a few lines in `donka-model`. |
| Resist instructions hidden in documents | promptfoo (MIT, acquired by OpenAI in March 2026), garak (NVIDIA, Apache-2.0), PyRIT (Microsoft, MIT) | **Not needed in the product.** The defence is the architecture: documents are data inside marked blocks, the model's answer can only become a proposal, the engine checks it and a person accepts it. **Adopt the test**: documents with hidden instructions in our own evaluation set, measured per model in CI. promptfoo may run beside it for red-team reports. |
| Agent and RAG builders | Dify, Langflow, n8n, Flowise | Not adopted: they would rebuild, in a second service, what Studio already does with checks they lack. |
| Chat front ends | CopilotKit, LibreChat, Open WebUI | Not adopted: the assistant lives inside the decision editor. |

## Decision

1. Keep the core: Studio's own model client, engine-checked proposals, sources and acceptance by
   a person.
2. Rebuild the drafting loop as the staged pipeline above, behind the same routes, one stage per
   story, measured by the evaluation set at each step.
3. Add a document reader interface with the built-in reader as default, and two optional readers:
   a Docling service (a `documents` profile in Compose, found by Studio when it is up) and the
   configured vision model. PaddleOCR-VL and MinerU plug in behind the same interface on GPU
   installations.
4. Stream the assistant's answers with the AI SDK and shadcn/ui's chat components.
5. Emit OpenTelemetry GenAI spans for every model call; document plugging Langfuse, Phoenix or
   OpenObserve; bundle none.
6. Measure resistance to hidden instructions in our own evaluation set.

## Consequences

- Scanned and table-heavy procedures become readable without changing what a person reviews.
- A manual of any length is read whole, since each section is sent alone; the cost is more model
  calls per document, shown in the coverage report and the evaluation results.
- The editor confirms the data before rules are drafted: one more step, which the research shows
  is where accuracy is won.
- A bank that wants none of the optional services keeps today's behaviour.
- Each stage is a story with its own acceptance criteria and its own measured effect: DNK-119
  (streaming, agreed) and DNK-121 to DNK-124 (proposed, waiting for the owner's agreement) in the
  stage 2 backlog.
