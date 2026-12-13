FROM public.ecr.aws/lambda/python:3.13

RUN curl -fsSL https://truststore.pki.rds.amazonaws.com/global/global-bundle.pem \
        -o /etc/ssl/certs/rds-global-bundle.pem \
    && pip install --no-cache-dir "psycopg[binary]==3.2.6"

COPY infra/aws/deletion_worker.py "${LAMBDA_TASK_ROOT}/deletion_worker.py"

CMD ["deletion_worker.handler"]
