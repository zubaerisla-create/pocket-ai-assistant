FROM python:3.13-slim
RUN pip install --no-cache-dir "piper-tts[http]==1.8.0"
RUN useradd --system --uid 10001 --no-create-home app
USER 10001
ENTRYPOINT ["python", "-m", "piper.http_server", "--host", "0.0.0.0", "--port", "5000", "--data-dir", "/voices", "-m", "bn_BD-google-medium"]
