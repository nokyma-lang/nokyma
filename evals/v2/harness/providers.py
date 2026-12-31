"""Multi-provider LLM API clients with exact provider token usage & USD pricing.

Supports 3+ model families out of the box:
  - openai     (OpenAI & OpenAI-compatible /v1/chat/completions)
  - anthropic  (Anthropic /v1/messages)
  - google     (Google Gemini /v1beta/models/{model}:generateContent)

Never fabricates token counts with `len/4` in live mode: exact API `usage`
fields are recorded alongside `usage_source` ("provider_api" or "missing").
"""

from __future__ import annotations

import json
import os
import time
import urllib.request
from dataclasses import dataclass
from pathlib import Path

EVALS_V2_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_PRICING_PATH = EVALS_V2_ROOT / "pricing.json"


@dataclass
class ProviderResponse:
    content: str
    model_requested: str
    model_version: str
    provider: str
    model_family: str
    prompt_tokens: int
    completion_tokens: int
    cached_tokens: int
    total_tokens: int
    usage_source: str  # "provider_api" | "missing"
    usd_cost: float
    latency_ms: float


def load_pricing(pricing_path: Path | None = None) -> dict:
    p = pricing_path or DEFAULT_PRICING_PATH
    return json.loads(p.read_text(encoding="utf-8"))


def compute_usd_cost(
    model_name: str,
    prompt_tokens: int,
    completion_tokens: int,
    cached_tokens: int = 0,
    pricing: dict | None = None,
) -> float:
    table = (pricing or load_pricing()).get("models", {})
    entry = table.get(model_name)
    if entry is None:
        # Prefix match for versioned snapshots (e.g. gpt-4.1-2025-04-14 -> gpt-4.1)
        for key, val in sorted(table.items(), key=lambda kv: len(kv[0]), reverse=True):
            if model_name.startswith(key):
                entry = val
                break
    if entry is None:
        return 0.0
    uncached_in = max(0, prompt_tokens - cached_tokens)
    in_cost = (uncached_in / 1_000_000.0) * float(entry["input_per_1m"])
    cache_cost = (cached_tokens / 1_000_000.0) * float(entry.get("cached_input_per_1m", entry["input_per_1m"]))
    out_cost = (completion_tokens / 1_000_000.0) * float(entry["output_per_1m"])
    return round(in_cost + cache_cost + out_cost, 8)


def infer_provider(model: str) -> str:
    low = model.lower()
    if low.startswith("groq:"):
        return "groq"
    if low.startswith("openrouter:") or low.endswith(":free"):
        return "openrouter"
    if low.startswith("hf:") or low.startswith("huggingface:") or "/" in model:
        return "huggingface"
    if low.startswith("claude"):
        return "anthropic"
    if low.startswith("gemini"):
        return "google"
    return "openai"


def infer_hf_family(model: str) -> str:
    clean = (
        model.split(":", 1)[1]
        if model.lower().startswith(("hf:", "huggingface:", "openrouter:", "groq:"))
        else model
    )
    low = clean.lower()
    org = clean.split("/", 1)[0].lower() if "/" in clean else low
    if "qwen" in low:
        return "qwen"
    if "llama" in low or "meta" in org:
        return "llama"
    if "deepseek" in low:
        return "deepseek"
    if "mistral" in low or "mixtral" in low:
        return "mistral"
    if "google" in org or "gemma" in low:
        return "google"
    if "nvidia" in org or "nemotron" in low:
        return "nvidia"
    return f"open:{org}"


def call_provider(
    model: str,
    messages: list[dict[str, str]],
    temperature: float,
    provider: str | None = None,
    pricing: dict | None = None,
    timeout_s: int = 120,
) -> ProviderResponse:
    prov = provider or infer_provider(model)
    if prov == "openai":
        return _call_openai(model, messages, temperature, pricing, timeout_s)
    if prov == "anthropic":
        return _call_anthropic(model, messages, temperature, pricing, timeout_s)
    if prov == "google":
        return _call_gemini(model, messages, temperature, pricing, timeout_s)
    if prov == "huggingface":
        return _call_huggingface(model, messages, temperature, pricing, timeout_s)
    if prov == "openrouter":
        return _call_openrouter(model, messages, temperature, pricing, timeout_s)
    if prov == "groq":
        return _call_groq(model, messages, temperature, pricing, timeout_s)
    raise ValueError(f"Unsupported provider: {prov!r}")


def _call_openai(
    model: str,
    messages: list[dict[str, str]],
    temperature: float,
    pricing: dict | None,
    timeout_s: int,
) -> ProviderResponse:
    api_key = os.environ.get("OPENAI_API_KEY", "")
    if not api_key:
        raise RuntimeError("OPENAI_API_KEY is required for OpenAI provider")
    base_url = os.environ.get("OPENAI_BASE_URL", "https://api.openai.com/v1").rstrip("/")
    payload = json.dumps({
        "model": model,
        "temperature": temperature,
        "messages": messages,
    }).encode("utf-8")
    req = urllib.request.Request(
        f"{base_url}/chat/completions",
        data=payload,
        headers={
            "Content-Type": "application/json",
            "Authorization": f"Bearer {api_key}",
        },
        method="POST",
    )
    t0 = time.perf_counter()
    with urllib.request.urlopen(req, timeout=timeout_s) as resp:
        body = json.loads(resp.read().decode("utf-8"))
    latency_ms = (time.perf_counter() - t0) * 1000.0

    content = body["choices"][0]["message"]["content"]
    model_version = str(body.get("model") or model)
    usage = body.get("usage")
    if isinstance(usage, dict) and "prompt_tokens" in usage and "completion_tokens" in usage:
        p_tok = int(usage["prompt_tokens"])
        c_tok = int(usage["completion_tokens"])
        cached = int(usage.get("prompt_tokens_details", {}).get("cached_tokens", 0) or 0)
        t_tok = int(usage.get("total_tokens", p_tok + c_tok))
        usage_src = "provider_api"
    else:
        p_tok = c_tok = cached = t_tok = 0
        usage_src = "missing"

    return ProviderResponse(
        content=content,
        model_requested=model,
        model_version=model_version,
        provider="openai",
        model_family="openai",
        prompt_tokens=p_tok,
        completion_tokens=c_tok,
        cached_tokens=cached,
        total_tokens=t_tok,
        usage_source=usage_src,
        usd_cost=compute_usd_cost(model, p_tok, c_tok, cached, pricing),
        latency_ms=round(latency_ms, 2),
    )


def _call_anthropic(
    model: str,
    messages: list[dict[str, str]],
    temperature: float,
    pricing: dict | None,
    timeout_s: int,
) -> ProviderResponse:
    api_key = os.environ.get("ANTHROPIC_API_KEY", "")
    if not api_key:
        raise RuntimeError("ANTHROPIC_API_KEY is required for Anthropic provider")
    base_url = os.environ.get("ANTHROPIC_BASE_URL", "https://api.anthropic.com/v1").rstrip("/")
    system_parts = [m["content"] for m in messages if m["role"] == "system"]
    chat_msgs = [m for m in messages if m["role"] != "system"]
    body_req: dict = {
        "model": model,
        "max_tokens": 4096,
        "temperature": temperature,
        "messages": chat_msgs,
    }
    if system_parts:
        body_req["system"] = "\n\n".join(system_parts)

    req = urllib.request.Request(
        f"{base_url}/messages",
        data=json.dumps(body_req).encode("utf-8"),
        headers={
            "Content-Type": "application/json",
            "x-api-key": api_key,
            "anthropic-version": "2023-06-01",
        },
        method="POST",
    )
    t0 = time.perf_counter()
    with urllib.request.urlopen(req, timeout=timeout_s) as resp:
        body = json.loads(resp.read().decode("utf-8"))
    latency_ms = (time.perf_counter() - t0) * 1000.0

    blocks = body.get("content", [])
    content = "\n".join(b.get("text", "") for b in blocks if b.get("type") == "text")
    model_version = str(body.get("model") or model)
    usage = body.get("usage")
    if isinstance(usage, dict) and "input_tokens" in usage and "output_tokens" in usage:
        p_tok = int(usage["input_tokens"])
        c_tok = int(usage["output_tokens"])
        cached = int(usage.get("cache_read_input_tokens", 0) or 0)
        t_tok = p_tok + c_tok
        usage_src = "provider_api"
    else:
        p_tok = c_tok = cached = t_tok = 0
        usage_src = "missing"

    return ProviderResponse(
        content=content,
        model_requested=model,
        model_version=model_version,
        provider="anthropic",
        model_family="anthropic",
        prompt_tokens=p_tok,
        completion_tokens=c_tok,
        cached_tokens=cached,
        total_tokens=t_tok,
        usage_source=usage_src,
        usd_cost=compute_usd_cost(model, p_tok, c_tok, cached, pricing),
        latency_ms=round(latency_ms, 2),
    )


def _call_gemini(
    model: str,
    messages: list[dict[str, str]],
    temperature: float,
    pricing: dict | None,
    timeout_s: int,
) -> ProviderResponse:
    api_key = os.environ.get("GEMINI_API_KEY") or os.environ.get("GOOGLE_API_KEY", "")
    if not api_key:
        raise RuntimeError("GEMINI_API_KEY (or GOOGLE_API_KEY) is required for Google provider")
    base_url = os.environ.get(
        "GEMINI_BASE_URL", "https://generativelanguage.googleapis.com/v1beta"
    ).rstrip("/")
    system_parts = [m["content"] for m in messages if m["role"] == "system"]
    contents = []
    for m in messages:
        if m["role"] == "system":
            continue
        role = "model" if m["role"] == "assistant" else "user"
        contents.append({"role": role, "parts": [{"text": m["content"]}]})

    body_req: dict = {
        "contents": contents,
        "generationConfig": {"temperature": temperature},
    }
    if system_parts:
        body_req["systemInstruction"] = {"parts": [{"text": "\n\n".join(system_parts)}]}

    req = urllib.request.Request(
        f"{base_url}/models/{model}:generateContent?key={api_key}",
        data=json.dumps(body_req).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    t0 = time.perf_counter()
    with urllib.request.urlopen(req, timeout=timeout_s) as resp:
        body = json.loads(resp.read().decode("utf-8"))
    latency_ms = (time.perf_counter() - t0) * 1000.0

    cand = body["candidates"][0]
    parts = cand.get("content", {}).get("parts", [])
    content = "\n".join(p.get("text", "") for p in parts if "text" in p)
    model_version = str(body.get("modelVersion") or model)
    usage = body.get("usageMetadata")
    if isinstance(usage, dict) and "promptTokenCount" in usage:
        p_tok = int(usage.get("promptTokenCount", 0))
        c_tok = int(usage.get("candidatesTokenCount", 0))
        cached = int(usage.get("cachedContentTokenCount", 0) or 0)
        t_tok = int(usage.get("totalTokenCount", p_tok + c_tok))
        usage_src = "provider_api"
    else:
        p_tok = c_tok = cached = t_tok = 0
        usage_src = "missing"

    return ProviderResponse(
        content=content,
        model_requested=model,
        model_version=model_version,
        provider="google",
        model_family="google",
        prompt_tokens=p_tok,
        completion_tokens=c_tok,
        cached_tokens=cached,
        total_tokens=t_tok,
        usage_source=usage_src,
        usd_cost=compute_usd_cost(model, p_tok, c_tok, cached, pricing),
        latency_ms=round(latency_ms, 2),
    )


def _call_huggingface(
    model: str,
    messages: list[dict[str, str]],
    temperature: float,
    pricing: dict | None,
    timeout_s: int,
) -> ProviderResponse:
    api_key = os.environ.get("HF_TOKEN") or os.environ.get("HUGGINGFACE_API_KEY", "")
    if not api_key:
        raise RuntimeError("HF_TOKEN (or HUGGINGFACE_API_KEY) is required for Hugging Face provider")
    base_url = os.environ.get("HF_BASE_URL", "https://router.huggingface.co/v1").rstrip("/")
    clean_model = (
        model.split(":", 1)[1] if model.lower().startswith(("hf:", "huggingface:")) else model
    )
    payload = json.dumps({
        "model": clean_model,
        "temperature": temperature,
        "messages": messages,
    }).encode("utf-8")
    req = urllib.request.Request(
        f"{base_url}/chat/completions",
        data=payload,
        headers={
            "Content-Type": "application/json",
            "Authorization": f"Bearer {api_key}",
        },
        method="POST",
    )
    t0 = time.perf_counter()
    with urllib.request.urlopen(req, timeout=timeout_s) as resp:
        body = json.loads(resp.read().decode("utf-8"))
    latency_ms = (time.perf_counter() - t0) * 1000.0

    content = body["choices"][0]["message"]["content"]
    model_version = str(body.get("model") or clean_model)
    usage = body.get("usage")
    if isinstance(usage, dict) and "prompt_tokens" in usage and "completion_tokens" in usage:
        p_tok = int(usage["prompt_tokens"])
        c_tok = int(usage["completion_tokens"])
        cached = int(usage.get("prompt_tokens_details", {}).get("cached_tokens", 0) or 0)
        t_tok = int(usage.get("total_tokens", p_tok + c_tok))
        usage_src = "provider_api"
    else:
        p_tok = c_tok = cached = t_tok = 0
        usage_src = "missing"

    return ProviderResponse(
        content=content,
        model_requested=model,
        model_version=model_version,
        provider="huggingface",
        model_family=infer_hf_family(clean_model),
        prompt_tokens=p_tok,
        completion_tokens=c_tok,
        cached_tokens=cached,
        total_tokens=t_tok,
        usage_source=usage_src,
        usd_cost=compute_usd_cost(clean_model, p_tok, c_tok, cached, pricing),
        latency_ms=round(latency_ms, 2),
    )


def _call_openrouter(
    model: str,
    messages: list[dict[str, str]],
    temperature: float,
    pricing: dict | None,
    timeout_s: int,
) -> ProviderResponse:
    api_key = os.environ.get("OPENROUTER_API_KEY", "")
    if not api_key:
        raise RuntimeError("OPENROUTER_API_KEY is required for OpenRouter provider")
    base_url = os.environ.get("OPENROUTER_BASE_URL", "https://openrouter.ai/api/v1").rstrip("/")
    clean_model = model.split(":", 1)[1] if model.lower().startswith("openrouter:") else model
    payload = json.dumps({
        "model": clean_model,
        "temperature": temperature,
        "messages": messages,
    }).encode("utf-8")
    req = urllib.request.Request(
        f"{base_url}/chat/completions",
        data=payload,
        headers={
            "Content-Type": "application/json",
            "Authorization": f"Bearer {api_key}",
            "HTTP-Referer": "https://github.com/nokyma-lang/nokyma",
            "X-Title": "Nokyma evals/v2",
        },
        method="POST",
    )
    t0 = time.perf_counter()
    last_err: Exception | None = None
    body: dict | None = None
    for attempt in range(3):
        try:
            with urllib.request.urlopen(req, timeout=timeout_s) as resp:
                body = json.loads(resp.read().decode("utf-8"))
            break
        except urllib.error.HTTPError as e:
            last_err = e
            if e.code in (429, 502, 503, 504) and attempt < 2:
                time.sleep(3.0 * (attempt + 1))
                continue
            raise
    if body is None:
        assert last_err is not None
        raise last_err
    latency_ms = (time.perf_counter() - t0) * 1000.0

    content = body["choices"][0]["message"].get("content") or ""
    model_version = str(body.get("model") or clean_model)
    usage = body.get("usage")
    if isinstance(usage, dict) and "prompt_tokens" in usage and "completion_tokens" in usage:
        p_tok = int(usage["prompt_tokens"])
        c_tok = int(usage["completion_tokens"])
        cached = int(usage.get("prompt_tokens_details", {}).get("cached_tokens", 0) or 0)
        t_tok = int(usage.get("total_tokens", p_tok + c_tok))
        usage_src = "provider_api"
    else:
        p_tok = c_tok = cached = t_tok = 0
        usage_src = "missing"

    cost = 0.0 if clean_model.endswith(":free") else compute_usd_cost(clean_model, p_tok, c_tok, cached, pricing)
    return ProviderResponse(
        content=content,
        model_requested=model,
        model_version=model_version,
        provider="openrouter",
        model_family=infer_hf_family(clean_model),
        prompt_tokens=p_tok,
        completion_tokens=c_tok,
        cached_tokens=cached,
        total_tokens=t_tok,
        usage_source=usage_src,
        usd_cost=cost,
        latency_ms=round(latency_ms, 2),
    )


def _call_groq(
    model: str,
    messages: list[dict[str, str]],
    temperature: float,
    pricing: dict | None,
    timeout_s: int,
) -> ProviderResponse:
    api_key = os.environ.get("GROQ_API_KEY", "")
    if not api_key:
        raise RuntimeError("GROQ_API_KEY is required for Groq provider")
    base_url = os.environ.get("GROQ_BASE_URL", "https://api.groq.com/openai/v1").rstrip("/")
    clean_model = model.split(":", 1)[1] if model.lower().startswith("groq:") else model
    payload = json.dumps({
        "model": clean_model,
        "temperature": temperature,
        "messages": messages,
    }).encode("utf-8")
    req = urllib.request.Request(
        f"{base_url}/chat/completions",
        data=payload,
        headers={
            "Content-Type": "application/json",
            "Authorization": f"Bearer {api_key}",
            "User-Agent": "nokyma-evals-v2/0.10.0",
        },
        method="POST",
    )
    t0 = time.perf_counter()
    last_err: Exception | None = None
    body: dict | None = None
    for attempt in range(5):
        try:
            with urllib.request.urlopen(req, timeout=timeout_s) as resp:
                body = json.loads(resp.read().decode("utf-8"))
            break
        except urllib.error.HTTPError as e:
            last_err = e
            if e.code in (429, 502, 503, 504) and attempt < 4:
                ra = e.headers.get("Retry-After") if e.headers else None
                try:
                    wait_s = min(65.0, max(5.0, float(ra) + 1.0)) if ra else 12.0 * (attempt + 1)
                except ValueError:
                    wait_s = 12.0 * (attempt + 1)
                time.sleep(wait_s)
                continue
            raise
    if body is None:
        assert last_err is not None
        raise last_err
    latency_ms = (time.perf_counter() - t0) * 1000.0

    content = body["choices"][0]["message"].get("content") or ""
    model_version = str(body.get("model") or clean_model)
    usage = body.get("usage")
    if isinstance(usage, dict) and "prompt_tokens" in usage and "completion_tokens" in usage:
        p_tok = int(usage["prompt_tokens"])
        c_tok = int(usage["completion_tokens"])
        cached = int(usage.get("prompt_tokens_details", {}).get("cached_tokens", 0) or 0)
        t_tok = int(usage.get("total_tokens", p_tok + c_tok))
        usage_src = "provider_api"
    else:
        p_tok = c_tok = cached = t_tok = 0
        usage_src = "missing"

    return ProviderResponse(
        content=content,
        model_requested=model,
        model_version=model_version,
        provider="groq",
        model_family=infer_hf_family(clean_model),
        prompt_tokens=p_tok,
        completion_tokens=c_tok,
        cached_tokens=cached,
        total_tokens=t_tok,
        usage_source=usage_src,
        usd_cost=compute_usd_cost(clean_model, p_tok, c_tok, cached, pricing),
        latency_ms=round(latency_ms, 2),
    )



