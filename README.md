# Firm

匿名想法发布与支持网站。

线上地址：https://firm.tianfu-lider.top/

## 功能

- 匿名发布想法，无需注册。
- 内容审核后公开展示。
- 支持想法点赞，并按热度展示 Top20。
- 支持单条想法分享链接与二维码。
- 后端提供健康检查、分页列表、单条详情、发布、点赞接口。

## 技术栈

- Backend: Rust, axum, sqlx, PostgreSQL
- Frontend: Vite, React, TypeScript, Tailwind CSS
- Moderation: 本地规则审核；可选 Alibaba Cloud Green TextModeration
- Deploy: Nginx 静态文件 + `/api/*` 反向代理到 `127.0.0.1:34567`

## 目录

```text
backend/        Rust API 服务
frontend/       React 前端
migrations/     PostgreSQL 数据库迁移
moderation/     内容审核辅助脚本
deploy/aliyun/  阿里云部署脚本与示例配置
```

## 本地开发

安装依赖：

```powershell
rtk npm install --prefix frontend
rtk npm install --prefix moderation
```

启动前端：

```powershell
rtk npm run dev --prefix frontend
```

启动后端前需准备 PostgreSQL，并设置 `DATABASE_URL`、`COOKIE_SECRET`、`HASH_SECRET` 等环境变量。可参考：

```text
deploy/aliyun/firm-api.env.example
```

## 检查与构建

```powershell
rtk cargo fmt --check
rtk cargo clippy -p firm-api -- -D warnings
rtk cargo test -p firm-api --no-run
rtk npm run build --prefix frontend
```

完整集成测试需要 PostgreSQL：

```powershell
$env:FIRM_TEST_DATABASE_URL='postgres://firm:firm@127.0.0.1:5432/firm_test'
rtk cargo test -p firm-api
```

## 部署说明

本仓库包含阿里云部署脚本，但不包含任何生产秘钥或真实部署配置。

部署前复制示例配置：

```bash
cp deploy/aliyun/firm-api.env.example deploy/aliyun/firm-api.env
```

然后填写强随机生产值：

- `DATABASE_URL`
- `COOKIE_SECRET`
- `HASH_SECRET`
- `ALIYUN_ACCESS_KEY_ID`
- `ALIYUN_ACCESS_KEY_SECRET`

真实 `firm-api.env`、`.env`、日志、构建产物、压缩包、证书和私钥均不应提交到仓库。

## 内容审核

默认使用本地规则审核：

```bash
MODERATION_PROVIDER=local_rules
```

可选 Alibaba Cloud 审核：

```bash
MODERATION_PROVIDER=aliyun
ALIYUN_ACCESS_KEY_ID=...
ALIYUN_ACCESS_KEY_SECRET=...
ALIYUN_REGION_ID=cn-beijing
ALIYUN_MODERATION_SERVICE=comment_detection_pro
ALIYUN_MODERATION_HELPER=/opt/firm/moderation/aliyun-text-moderation.mjs
```

AccessKey 需要有调用 Green `TextModeration` 的权限，并在对应地域启用审核服务。


