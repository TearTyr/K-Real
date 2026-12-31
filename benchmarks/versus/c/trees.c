#include "check.h"
typedef struct Node {
    struct Node *left, *right;
} Node;
static Node *build(int64_t depth) {
    Node *node = need(malloc(sizeof *node));
    node->left = depth == 0 ? NULL : build(sub(depth, 1));
    node->right = depth == 0 ? NULL : build(sub(depth, 1));
    return node;
}
static int64_t count(const Node *node) {
    if (!node->left) return 1;
    return add(add(1, count(node->left)), count(node->right));
}
static void drop(Node *node) {
    if (!node) return;
    drop(node->left);
    drop(node->right);
    free(node);
}
int64_t solve(int64_t rounds) {
    int64_t total = 0;
    for (int64_t r = 0; r < rounds; r++) {
        Node *root = build(10);
        total = add(total, count(root));
        drop(root);
    }
    return total;
}
PROGRAM(60)
