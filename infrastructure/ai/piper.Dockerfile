# Reads text aloud: a natural Bangla voice (VITS), and Piper for English.
FROM python:3.11-slim AS build
RUN apt-get update && apt-get install -y --no-install-recommends build-essential \
    && rm -rf /var/lib/apt/lists/*
RUN python -m venv /venv
ENV PATH=/venv/bin:$PATH
# The CPU build of torch: a tenth of the size, and there is no graphics card.
RUN pip install --no-cache-dir torch==2.5.1 --index-url https://download.pytorch.org/whl/cpu
RUN pip install --no-cache-dir "TTS==0.22.0" "transformers==4.46.3" "piper-tts==1.8.0"

FROM python:3.11-slim
COPY --from=build /venv /venv
ENV PATH=/venv/bin:$PATH \
    HOME=/tmp \
    NUMBA_CACHE_DIR=/tmp \
    MPLCONFIGDIR=/tmp
COPY voice_server.py /app/voice_server.py
RUN useradd --system --uid 10001 --no-create-home app
USER 10001
ENTRYPOINT ["python", "/app/voice_server.py", "--voices", "/voices", "--bangla", "/bangla"]
