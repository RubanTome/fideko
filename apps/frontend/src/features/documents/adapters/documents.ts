import { invoke, logger } from "#platform";
import type { DocumentContent, DocumentInput, FinanceDocument } from "../types";

export const listDocuments = async (): Promise<FinanceDocument[]> => {
  try {
    return await invoke<FinanceDocument[]>("list_documents");
  } catch (e) {
    logger.error("Error listing documents.");
    throw e;
  }
};

export const getDocumentContent = async (id: string): Promise<DocumentContent> => {
  try {
    return await invoke<DocumentContent>("get_document_content", { id });
  } catch (e) {
    logger.error("Error opening a document.");
    throw e;
  }
};

/** `content` is the file in base64. */
export const createDocument = async (
  details: DocumentInput,
  content: string,
): Promise<FinanceDocument> => {
  try {
    return await invoke<FinanceDocument>("create_document", {
      document: { ...details, content },
    });
  } catch (e) {
    logger.error("Error adding a document.");
    throw e;
  }
};

export const updateDocument = async (
  id: string,
  details: DocumentInput,
): Promise<FinanceDocument> => {
  try {
    return await invoke<FinanceDocument>("update_document", { id, details });
  } catch (e) {
    logger.error("Error updating a document.");
    throw e;
  }
};

export const deleteDocument = async (id: string): Promise<void> => {
  try {
    return await invoke<void>("delete_document", { id });
  } catch (e) {
    logger.error("Error deleting a document.");
    throw e;
  }
};

/** Makes these the only documents of an entry. */
export const setActivityDocuments = async (
  activityId: string,
  documentIds: string[],
): Promise<void> => {
  try {
    return await invoke<void>("set_activity_documents", { activityId, documentIds });
  } catch (e) {
    logger.error("Error attaching documents to an entry.");
    throw e;
  }
};
