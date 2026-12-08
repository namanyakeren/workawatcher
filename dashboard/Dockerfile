FROM node:26-alpine

WORKDIR /app
COPY package.json ./
COPY src ./src
COPY public ./public

ENV PORT=8787 \
    DB_PATH=/data/watcher.db
VOLUME /data
EXPOSE 8787

CMD ["node", "src/server.ts"]
