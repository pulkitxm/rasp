FROM --platform=linux/amd64 node:22 AS build
MAINTAINER someone@example.com
LABEL Name="app" maintainer="x" org.opencontainers.image.created="today"
ENV A=1 B=$A
ENV PATH $PATH:/opt/bin
ARG VERSION
WORKDIR app
WORKDIR "/srv/app"
COPY package.json yarn.lock .
COPY package.json yarn.lock dest
ADD src /src
ADD https://example.com/file.tar.gz /tmp/
ADD release.tar.gz /opt/
COPY archive.tar.gz /tmp/
RUN tar -xzf /tmp/archive.tar.gz
EXPOSE 80 443/tcp 70000
EXPOSE $PORT 8080-8090
VOLUME ["/data"]
SHELL ["/bin/bash", "-c"]
RUN curl -s https://example.com | tar xz
SHELL ["/bin/bash", "-o", "pipefail", "-c"]
RUN curl -s https://example.com | tar xz
RUN wget https://example.com/a
HEALTHCHECK CMD curl -f http://localhost/
HEALTHCHECK NONE
CMD npm start
CMD ["npm", "start"]
ENTRYPOINT /run.sh
ENTRYPOINT ["/run.sh"]
FROM node:22 AS build
FROM scratch
COPY --from=missing /a /a
COPY --from=build /srv/app /app
COPY --from=3 /a /a
ONBUILD RUN cd /tmp
ONBUILD COPY . .
STOPSIGNAL SIGTERM
USER root
