# syntax=docker/dockerfile:1
ARG BASE=debian
FROM ${BASE}:12 AS base
FROM ubuntu AS apt
RUN apt install curl
RUN apt-get update
RUN apt-get install curl wget=1.2 && apt-get upgrade
RUN apt-get update && apt-get install -y --no-install-recommends git && rm -rf /var/lib/apt/lists/*
FROM alpine:latest AS apk
RUN apk add curl
RUN apk --no-cache add python3=3.12.0-r0 && apk upgrade
RUN apk update && apk add git && rm -rf /var/cache/apk/*
FROM fedora:41 AS dnf
RUN dnf install httpd
RUN dnf install -y httpd-2.4 && dnf clean all
RUN yum install httpd
RUN yum install -y httpd-2.4.6 && yum clean all
FROM opensuse/leap:15 AS zypper
RUN zypper install vim
RUN zypper dist-upgrade && zypper install -y vim=9.0
FROM python:3.13 AS languages
RUN pip install requests flask==3.0.0
RUN pip install --no-cache-dir -r requirements.txt
RUN npm install express
RUN npm install -g typescript@5.0.0
RUN gem install rails
RUN gem install rails:7.1.0
RUN go install example.com/tool@latest
RUN cargo install ripgrep
RUN yarn install
RUN pipx install black
