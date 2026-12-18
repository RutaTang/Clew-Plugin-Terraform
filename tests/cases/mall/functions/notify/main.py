import json


def send(order):
    return {"sent": order["id"]}


def handler(event, context):
    order = json.loads(event)
    return send(order)
