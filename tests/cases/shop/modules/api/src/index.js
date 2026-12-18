const { DynamoDBClient } = require("@aws-sdk/client-dynamodb");

const client = new DynamoDBClient({});

async function listOrders() {
  return [];
}

exports.handler = async (event) => {
  const orders = await listOrders(client, event);
  return { statusCode: 200, body: JSON.stringify(orders) };
};
