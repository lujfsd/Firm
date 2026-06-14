import Green20220302, { TextModerationRequest } from "@alicloud/green20220302";
import OpenApi from "@alicloud/openapi-client";
import Util from "@alicloud/tea-util";

const content = process.argv[2] ?? "";

if (!content.trim()) {
  console.log(JSON.stringify({ decision: "reject", labels: ["empty"], request_id: null }));
  process.exit(0);
}

const accessKeyId = process.env.ALIBABA_CLOUD_ACCESS_KEY_ID || process.env.ALIYUN_ACCESS_KEY_ID;
const accessKeySecret = process.env.ALIBABA_CLOUD_ACCESS_KEY_SECRET || process.env.ALIYUN_ACCESS_KEY_SECRET;
const regionId = process.env.ALIYUN_REGION_ID || "cn-beijing";
const service = process.env.ALIYUN_MODERATION_SERVICE || "comment_detection_pro";

if (!accessKeyId || !accessKeySecret) {
  console.error("missing ALIBABA_CLOUD_ACCESS_KEY_ID/SECRET or ALIYUN_ACCESS_KEY_ID/SECRET");
  process.exit(2);
}

const GreenClient = Green20220302.default || Green20220302.Client || Green20220302;

const client = new GreenClient(
  new OpenApi.Config({
    accessKeyId,
    accessKeySecret,
    endpoint: `green-cip.${regionId}.aliyuncs.com`,
  }),
);

const request = new TextModerationRequest({
  service,
  serviceParameters: JSON.stringify({ content }),
});

try {
  const response = await client.textModerationWithOptions(request, new Util.RuntimeOptions({}));
  const body = response.body || {};
  if (String(body.code) !== "200") {
    console.error(`aliyun moderation error code=${body.code ?? "unknown"} message=${body.message ?? "unknown"}`);
    process.exit(1);
  }
  const data = body.data || {};
  const labels = [];
  if (data.labels) labels.push(String(data.labels));
  if (data.reason) labels.push(String(data.reason));
  const suggestion = String(data.suggestion || "").toLowerCase();
  const decision = suggestion === "pass" ? "pass" : "reject";

  console.log(
    JSON.stringify({
      decision,
      labels,
      request_id: body.requestId || body.requestID || null,
      suggestion: data.suggestion || null,
    }),
  );
} catch (error) {
  console.error(error?.message || String(error));
  process.exit(1);
}
